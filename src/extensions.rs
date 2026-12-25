//! Browser extensions. The engine runs them from an unpacked folder, so we unpack each into one of ours.

use std::{
    collections::BTreeMap,
    error::Error,
    fs, io,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

use serde::Serialize;
use serde_json::Value;
use webview2_com::{
    BrowserExtensionEnableCompletedHandler, BrowserExtensionRemoveCompletedHandler,
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2, ICoreWebView2_13, ICoreWebView2BrowserExtension, ICoreWebView2Profile7,
    },
    ProfileAddBrowserExtensionCompletedHandler, ProfileGetBrowserExtensionsCompletedHandler, take_pwstr,
};
use windows::{
    Win32::System::Threading::CREATE_NO_WINDOW,
    core::{BOOL, HSTRING, Interface, PWSTR},
};

use crate::language::tr;

/// Which folder each belongs to, by the number the engine gave it.
type Index = BTreeMap<String, String>;

/// Unpacked, but not yet running.
#[derive(Debug)]
pub struct Package {
    folder: PathBuf,
    pub name: String,
    pub version: String,
    /// Patterns of the sites it may read and change.
    pub sites: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Installed {
    id: String,
    name: String,
    version: String,
    enabled: bool,
    /// Addresses of its own pages.
    panel: Option<String>,
    options: Option<String>,
}

fn base(data: &Path) -> PathBuf {
    data.join("extensions")
}

fn load(data: &Path) -> Index {
    let file = fs::read(base(data).join("index.json")).ok();
    file.and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

fn save(data: &Path, index: &Index) -> io::Result<()> {
    fs::write(base(data).join("index.json"), serde_json::to_vec_pretty(index)?)
}

fn read_json(path: &Path) -> Option<Value> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).ok()
}

/// Unpacks a .zip or .crx file. This can take seconds.
pub fn unpack(data: &Path, file: &Path) -> Result<Package, Box<dyn Error>> {
    let new = base(data).join("new");
    let _ = fs::remove_dir_all(&new); // of a try that was cut off
    fs::create_dir_all(&new)?;
    let result = unpack_into(&new, file);
    if result.is_err() {
        let _ = fs::remove_dir_all(&new);
    }
    result
}

fn unpack_into(new: &Path, file: &Path) -> Result<Package, Box<dyn Error>> {
    let bytes = fs::read(file)?;
    let archive = new.join("package.zip");
    fs::write(&archive, zip_part(&bytes).ok_or_else(not_one)?)?;
    let content = new.join("content");
    fs::create_dir(&content)?;
    // Part of Windows. It refuses paths that lead out of the folder.
    let tar =
        PathBuf::from(std::env::var_os("SystemRoot").ok_or("no Windows folder")?).join("System32/tar.exe");
    let done = Command::new(tar)
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&content)
        .creation_flags(CREATE_NO_WINDOW.0)
        .output()?;
    if !done.status.success() {
        return Err(String::from_utf8_lossy(&done.stderr).into_owned().into());
    }
    // Some packages hold one folder with everything in it.
    let mut folders = vec![content.clone()];
    folders.extend(fs::read_dir(&content)?.flatten().map(|entry| entry.path()));
    let folder =
        folders.into_iter().find(|folder| folder.join("manifest.json").is_file()).ok_or_else(not_one)?;
    let manifest = read_json(&folder.join("manifest.json")).ok_or_else(not_one)?;
    // This one opens every view, ours with the passwords too.
    if permissions(&manifest).any(|permission| permission == "debugger") {
        return Err(tr!(
            "Ez a bővítmény a böngésző belsejéhez is hozzáférne („debugger” engedély), a mentett jelszavaidhoz is. Ezért a Moray nem engedi telepíteni.",
            "This extension could reach into the browser itself (the \"debugger\" permission), and so to your saved passwords. Moray does not allow that."
        )
        .into());
    }
    let _ = fs::remove_dir_all(folder.join("_metadata")); // of the store; the engine refuses such names
    let text = |key: &str| manifest[key].as_str().unwrap_or_default().to_owned();
    let name = translate(&folder, &manifest, &text("name"));
    if name.trim().is_empty() {
        return Err(not_one());
    }
    Ok(Package { name, version: text("version"), sites: sites(&manifest), folder })
}

fn not_one() -> Box<dyn Error> {
    tr!(
        "Ez a fájl nem bővítmény. Olyan .zip vagy .crx kell, amelyben van manifest.json.",
        "This file is not an extension. It takes a .zip or .crx with a manifest.json in it."
    )
    .into()
}

/// A .crx file is a .zip with a signature in front.
fn zip_part(bytes: &[u8]) -> Option<&[u8]> {
    let zip = if bytes.starts_with(b"Cr24") {
        let length = u32::from_le_bytes(bytes.get(8..12)?.try_into().ok()?);
        bytes.get(12usize.checked_add(length as usize)?..)?
    } else {
        bytes
    };
    zip.starts_with(b"PK").then_some(zip)
}

fn permissions(manifest: &Value) -> impl Iterator<Item = &str> {
    let lists = ["permissions", "optional_permissions", "host_permissions", "optional_host_permissions"];
    lists.into_iter().filter_map(|key| manifest[key].as_array()).flatten().filter_map(Value::as_str)
}

fn sites(manifest: &Value) -> Vec<String> {
    let scripts = manifest["content_scripts"].as_array().into_iter().flatten();
    let matches =
        scripts.filter_map(|script| script["matches"].as_array()).flatten().filter_map(Value::as_str);
    let mut sites: Vec<String> = permissions(manifest)
        .chain(matches)
        .filter(|site| *site == "<all_urls>" || site.contains("://"))
        .map(str::to_owned)
        .collect();
    sites.sort();
    sites.dedup();
    sites
}

/// Whether one of the patterns means every site.
pub fn is_everywhere(sites: &[String]) -> bool {
    sites.iter().any(|site| {
        site == "<all_urls>" || site.split("://").nth(1).is_some_and(|rest| rest.starts_with("*/"))
    })
}

/// Looks up a name such as `__MSG_appName__` in the extension's own language files.
fn translate(folder: &Path, manifest: &Value, name: &str) -> String {
    let Some(key) = name.strip_prefix("__MSG_").and_then(|name| name.strip_suffix("__")) else {
        return name.to_owned();
    };
    let language = manifest["default_locale"].as_str().unwrap_or("en");
    let texts = read_json(&folder.join("_locales").join(language).join("messages.json")).unwrap_or_default();
    let found =
        texts.as_object().and_then(|texts| texts.iter().find(|(other, _)| other.eq_ignore_ascii_case(key)));
    found.and_then(|(_, text)| text["message"].as_str()).unwrap_or(key).to_owned()
}

/// The same extension gets the same folder again, and with it its number and what it stored.
fn folder_name(name: &str) -> String {
    let letters = name.chars().map(|letter| if letter.is_alphanumeric() { letter } else { '-' });
    format!("x-{}", letters.take(60).collect::<String>().to_lowercase())
}

pub fn discard(data: &Path) {
    let _ = fs::remove_dir_all(base(data).join("new"));
}

/// Starts it in the profile of `view`, instead of an earlier version if there is one.
pub fn install(
    view: &ICoreWebView2,
    data: &Path,
    package: &Package,
    done: impl FnOnce(windows::core::Result<()>) + 'static,
) -> Result<(), Box<dyn Error>> {
    let name = folder_name(&package.name);
    let folder = base(data).join(&name);
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    fs::rename(&package.folder, &folder)?;
    discard(data);
    let data = data.to_owned();
    let handler = ProfileAddBrowserExtensionCompletedHandler::create(Box::new(move |result, extension| {
        let result = result.and_then(|()| {
            let Some(extension) = extension else { return Ok(()) };
            let mut index = load(&data);
            index.retain(|_, other| *other != name);
            index.insert(id(&extension)?, name);
            Ok(save(&data, &index)?)
        });
        done(result);
        Ok(())
    }));
    // SAFETY: `view` is alive, we are on its thread, and the string outlives the call.
    unsafe { profile(view)?.AddBrowserExtension(&HSTRING::from(folder.as_path()), &handler)? };
    Ok(())
}

fn profile(view: &ICoreWebView2) -> windows::core::Result<ICoreWebView2Profile7> {
    // SAFETY: the caller's view is alive and we are on its thread.
    unsafe { view.cast::<ICoreWebView2_13>()?.Profile()?.cast() }
}

fn id(extension: &ICoreWebView2BrowserExtension) -> windows::core::Result<String> {
    let mut id = PWSTR::null();
    // SAFETY: the out-pointer is a valid local; `take_pwstr` frees the string once.
    unsafe {
        extension.Id(&mut id)?;
        Ok(take_pwstr(id))
    }
}

/// Calls `done` with the extensions that we added.
fn with_all(
    view: &ICoreWebView2,
    done: impl FnOnce(Vec<ICoreWebView2BrowserExtension>) -> windows::core::Result<()> + 'static,
) -> windows::core::Result<()> {
    let handler = ProfileGetBrowserExtensionsCompletedHandler::create(Box::new(move |result, list| {
        result?;
        let Some(list) = list else { return Ok(()) };
        let mut count = 0;
        // SAFETY: the out-pointer is a valid local and `list` holds a reference.
        unsafe { list.Count(&mut count)? };
        // SAFETY: as above; the index is below the count.
        done((0..count).filter_map(|at| unsafe { list.GetValueAtIndex(at) }.ok()).collect())
    }));
    // SAFETY: `profile` is alive and we are on its thread.
    unsafe { profile(view)?.GetBrowserExtensions(&handler) }
}

pub fn list(
    view: &ICoreWebView2,
    data: &Path,
    done: impl FnOnce(Vec<Installed>) + 'static,
) -> windows::core::Result<()> {
    let data = data.to_owned();
    with_all(view, move |extensions| {
        let index = load(&data);
        let mut list = Vec::new();
        for extension in extensions {
            let id = id(&extension)?;
            let Some(folder) = index.get(&id).map(|folder| base(&data).join(folder)) else { continue };
            let mut enabled = BOOL::default();
            // SAFETY: the out-pointer is a valid local.
            unsafe { extension.IsEnabled(&mut enabled)? };
            let manifest = read_json(&folder.join("manifest.json")).unwrap_or_default();
            let page = |path: &Value| {
                let path = path.as_str()?.trim_start_matches('/');
                (!path.is_empty()).then(|| format!("chrome-extension://{id}/{path}"))
            };
            let options = &manifest["options_ui"]["page"];
            list.push(Installed {
                name: translate(&folder, &manifest, manifest["name"].as_str().unwrap_or(&id)),
                version: manifest["version"].as_str().unwrap_or_default().to_owned(),
                enabled: enabled.as_bool(),
                panel: page(&manifest["action"]["default_popup"]),
                options: page(if options.is_null() { &manifest["options_page"] } else { options }),
                id,
            });
        }
        list.sort_by_key(|extension| extension.name.to_lowercase());
        done(list);
        Ok(())
    })
}

pub fn enable(
    view: &ICoreWebView2,
    wanted: String,
    on: bool,
    done: impl FnOnce() + 'static,
) -> windows::core::Result<()> {
    with_all(view, move |extensions| {
        let Some(extension) = extensions.iter().find(|extension| id(extension).is_ok_and(|id| id == wanted))
        else {
            return Ok(());
        };
        let handler = BrowserExtensionEnableCompletedHandler::create(Box::new(move |_| {
            done();
            Ok(())
        }));
        // SAFETY: `extension` holds a reference and we are on its thread.
        unsafe { extension.Enable(on, &handler) }
    })
}

pub fn remove(
    view: &ICoreWebView2,
    data: &Path,
    wanted: String,
    done: impl FnOnce() + 'static,
) -> windows::core::Result<()> {
    let data = data.to_owned();
    with_all(view, move |extensions| {
        let Some(extension) = extensions.iter().find(|extension| id(extension).is_ok_and(|id| id == wanted))
        else {
            return Ok(());
        };
        let handler = BrowserExtensionRemoveCompletedHandler::create(Box::new(move |result| {
            if result.is_ok() {
                let mut index = load(&data);
                if let Some(folder) = index.remove(&wanted) {
                    let _ = fs::remove_dir_all(base(&data).join(folder));
                    save(&data, &index)?;
                }
            }
            done();
            Ok(())
        }));
        // SAFETY: `extension` holds a reference and we are on its thread.
        unsafe { extension.Remove(&handler) }
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_signature_in_front_of_a_package_is_skipped() {
        assert_eq!(zip_part(b"PK\x03\x04rest"), Some(&b"PK\x03\x04rest"[..]));
        assert_eq!(zip_part(b"Cr24\x03\0\0\0\x02\0\0\0..PK\x03\x04"), Some(&b"PK\x03\x04"[..]));
        for bad in [&b""[..], b"MZ", b"Cr24", b"Cr24\x03\0\0\0\xff\xff\xff\xff..PK"] {
            assert_eq!(zip_part(bad), None);
        }
    }

    #[test]
    fn the_sites_of_an_extension_are_found() {
        let manifest = json!({
            "permissions": ["storage", "https://a.hu/*"], "host_permissions": ["https://b.hu/*"],
            "content_scripts": [{ "matches": ["https://b.hu/*", "*://*.c.hu/*"] }],
        });
        let found = sites(&manifest);
        assert_eq!(found, ["*://*.c.hu/*", "https://a.hu/*", "https://b.hu/*"]);
        assert!(!is_everywhere(&found));
        for all in ["<all_urls>", "*://*/*", "https://*/*"] {
            assert!(is_everywhere(&[all.to_owned()]), "{all}");
        }
        assert!(permissions(&json!({ "optional_permissions": ["debugger"] })).any(|name| name == "debugger"));
    }

    #[test]
    fn a_name_cannot_lead_out_of_the_folder() {
        assert_eq!(folder_name("..\\..\\Bad: Name/"), "x-------bad--name-");
        assert_eq!(folder_name("Őszi Bővítmény 2"), "x-őszi-bővítmény-2");
    }
}
