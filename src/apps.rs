//! Sites with a window, an icon and a place in the Start menu of their own.

use std::{
    collections::BTreeMap,
    error::Error,
    fs,
    path::{Path, PathBuf},
};

use crate::{block::host, install, language::tr};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// The switch in the shortcuts, followed by the address.
pub const SWITCH: &str = "--app=";
/// In every direction, so a small file is enough for any screen.
pub const ICON_SIZE: usize = 256;

pub struct Apps {
    data: PathBuf,
    /// Names by host. The name is also that of the shortcut.
    names: BTreeMap<String, String>,
}

impl Apps {
    /// A damaged file means that there are none.
    pub fn load(data: &Path) -> Self {
        let names = fs::read(data.join("apps.json")).ok().and_then(|text| serde_json::from_slice(&text).ok());
        Self { data: data.into(), names: names.unwrap_or_default() }
    }

    pub fn name(&self, url: &str) -> Option<&str> {
        self.names.get(&host(url)?).map(String::as_str)
    }

    pub fn icon(&self, url: &str) -> Option<PathBuf> {
        // The colons of an IPv6 address cannot stand in the name of a file.
        let name: String = host(url)?.chars().map(|c| if c == ':' { '-' } else { c }).collect();
        Some(self.data.join("apps").join(format!("{name}.ico")))
    }

    /// `png` is `ICON_SIZE` wide and high.
    pub fn add(&mut self, url: &str, name: &str, png: &[u8]) -> Result<()> {
        let (Some(host), Some(icon)) = (host(url), self.icon(url)) else {
            return Err(tr!("nincs címe", "it has no address").into());
        };
        let taken = self.names.iter().any(|(other, taken)| *other != host && taken == name);
        let name = if taken { format!("{name} ({})", host.replace(':', "-")) } else { name.to_owned() };
        fs::create_dir_all(self.data.join("apps"))?;
        fs::write(&icon, ico(png)?)?;
        install::create_app_shortcut(&name, &format!("{SWITCH}{url}"), &icon, &id(&host))?;
        self.names.insert(host, name);
        self.save()
    }

    pub fn remove(&mut self, url: &str) -> Result<()> {
        if let (Some(name), Some(icon)) = (self.name(url), self.icon(url)) {
            install::remove_app_shortcut(name)?;
            let _ = fs::remove_file(icon); // only a leftover
        }
        host(url).and_then(|host| self.names.remove(&host));
        self.save()
    }

    /// Before the program itself goes, or the shortcuts would lead nowhere.
    pub fn remove_all(&mut self) -> Result<()> {
        for name in std::mem::take(&mut self.names).values() {
            install::remove_app_shortcut(name)?;
        }
        self.save()
    }

    fn save(&self) -> Result<()> {
        Ok(fs::write(self.data.join("apps.json"), serde_json::to_vec(&self.names)?)?)
    }
}

/// Keeps the windows of an app together on the taskbar, apart from the browser.
pub fn id(host: &str) -> String {
    format!("Moray.App.{}", host.chars().take(100).collect::<String>())
}

/// Windows takes a PNG in an icon file as it is; only a header goes before it.
fn ico(png: &[u8]) -> Result<Vec<u8>> {
    let size = (ICON_SIZE as u32).to_be_bytes();
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") || png.get(16..24) != Some(&[size, size].concat()) {
        return Err(tr!("rossz ikon", "bad icon").into());
    }
    let mut file = vec![0, 0, 1, 0, 1, 0]; // an icon, one picture
    file.extend([0, 0, 0, 0, 1, 0, 32, 0]); // 0 stands for 256; 32 bits a pixel
    file.extend(u32::try_from(png.len())?.to_le_bytes());
    file.extend(22_u32.to_le_bytes()); // where the picture starts
    file.extend(png);
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_png_of_the_right_size_becomes_an_icon() {
        let png = |side: u32| {
            [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &side.to_be_bytes(), &side.to_be_bytes()].concat()
        };
        let icon = ico(&png(256)).unwrap();
        assert_eq!((icon.len(), &icon[22..]), (46, &png(256)[..]));
        assert!(ico(&png(255)).is_err() && ico(b"GIF89a").is_err() && ico(b"").is_err());
    }
}
