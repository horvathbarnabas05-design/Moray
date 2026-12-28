//! Saved logins: one file encrypted by Windows (DPAPI) for the current user,
//! plus the CSV format that Chrome, Edge and Firefox import and export.
//!
//! Every call reads the file again, so passwords do not linger in memory and a
//! file that fails to decrypt is never overwritten.

use std::{error::Error, fs, path::Path};

use serde::{Deserialize, Serialize};
use url::Url;
use windows::{
    Win32::{
        Foundation::{HLOCAL, LocalFree},
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    },
    core::PCWSTR,
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

/// Column names and order match Chrome's export. No `Debug`: it must not be logged.
#[derive(Clone, Serialize, Deserialize)]
pub struct Login {
    #[serde(default)]
    pub name: String,
    pub url: String,
    pub username: String,
    pub password: String,
    #[serde(default)]
    pub note: String,
}

impl Login {
    fn is_for(&self, site: &str, username: &str) -> bool {
        self::site(&self.url) == site && self.username == username
    }
}

/// The part of an address a login belongs to: scheme, host and port.
pub fn site(url: &str) -> String {
    match Url::parse(url).map(|url| url.origin()) {
        Ok(origin) if origin.is_tuple() => origin.ascii_serialization(),
        _ => url.to_owned(), // e.g. android:// entries: kept for export, never filled
    }
}

/// Whether a login saved for `saved` may be filled in on `page`. A secure page also gets what was
/// saved with or without `www.`, or before the site became secure; never the other way around.
// ponytail: login.example.com and example.com stay separate; the public suffix list could join them.
fn fits(saved: &str, page: &str) -> bool {
    fn bare(url: &Url) -> Option<&str> {
        let host = url.host_str().filter(|_| url.port().is_none())?;
        Some(host.strip_prefix("www.").unwrap_or(host))
    }
    if site(saved) == site(page) {
        return true;
    }
    let (Ok(saved), Ok(page)) = (Url::parse(saved), Url::parse(page)) else { return false };
    page.scheme() == "https"
        && matches!(saved.scheme(), "http" | "https")
        && bare(&page).is_some()
        && bare(&saved) == bare(&page)
}

/// The logins for `page`, those of its exact address first, each user once.
pub fn for_page(logins: Vec<Login>, page: &str) -> Vec<Login> {
    let exact = site(page);
    let (mut here, others): (Vec<_>, Vec<_>) = logins
        .into_iter()
        .filter(|login| fits(&login.url, page))
        .partition(|login| site(&login.url) == exact);
    for login in others {
        if !here.iter().any(|known| known.username == login.username) {
            here.push(login);
        }
    }
    here
}

pub fn load(path: &Path) -> Result<Vec<Login>> {
    match fs::read(path) {
        Ok(bytes) => Ok(serde_json::from_slice(&crypt(&bytes, false)?)?),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error.into()),
    }
}

fn store(path: &Path, logins: &[Login]) -> Result<()> {
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, crypt(&serde_json::to_vec(logins)?, true)?)?;
    Ok(fs::rename(&temporary, path)?) // a crash leaves the old or the new file, never half
}

/// Adds a login, or updates the password of the same user on the same site.
pub fn save(path: &Path, login: Login) -> Result<()> {
    let mut logins = load(path)?;
    let site = site(&login.url);
    match logins.iter_mut().find(|old| old.is_for(&site, &login.username)) {
        Some(old) => old.password = login.password,
        None => logins.push(login),
    }
    store(path, &logins)
}

pub fn delete(path: &Path, site: &str, username: &str) -> Result<()> {
    let mut logins = load(path)?;
    logins.retain(|login| !login.is_for(site, username));
    store(path, &logins)
}

/// Writes every login to `csv` in plain text and returns how many there were.
pub fn export(path: &Path, csv: &Path) -> Result<usize> {
    let logins = load(path)?;
    let mut writer = csv::Writer::from_path(csv)?;
    for login in &logins {
        writer.serialize(login)?;
    }
    writer.flush()?;
    Ok(logins.len())
}

/// Any broken row aborts before anything is stored. Returns the same as [`add`].
pub fn import(path: &Path, csv: &Path) -> Result<(usize, usize)> {
    let logins = csv::Reader::from_path(csv)?.deserialize().collect::<std::result::Result<_, _>>()?;
    add(path, logins)
}

/// Returns (added, skipped). Logins already here win: the others may be older.
pub fn add(path: &Path, others: Vec<Login>) -> Result<(usize, usize)> {
    let mut logins = load(path)?;
    let (before, rows) = (logins.len(), others.len());
    for login in others {
        let site = site(&login.url);
        if !login.password.is_empty() && !logins.iter().any(|old| old.is_for(&site, &login.username)) {
            logins.push(login);
        }
    }
    store(path, &logins)?;
    let added = logins.len() - before;
    Ok((added, rows - added))
}

fn crypt(data: &[u8], encrypt: bool) -> Result<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: data.len().try_into()?, pbData: data.as_ptr().cast_mut() };
    let mut output = CRYPT_INTEGER_BLOB::default();
    let flags = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: `input` describes `data`, which outlives the call and is only read.
    // On success Windows hands us `output`, copied once and then freed once.
    unsafe {
        if encrypt {
            CryptProtectData(&input, PCWSTR::null(), None, None, None, flags, &mut output)?;
        } else {
            CryptUnprotectData(&input, None, None, None, None, flags, &mut output)?;
        }
        let bytes = std::slice::from_raw_parts(output.pbData, output.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(output.pbData.cast())));
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn login(url: &str, username: &str, password: &str) -> Login {
        Login {
            name: String::new(),
            url: url.into(),
            username: username.into(),
            password: password.into(),
            note: String::new(),
        }
    }

    /// One pass over the whole life of the file, in a folder of its own.
    #[test]
    fn logins_survive_storage_export_and_import() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("moray-test-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let (file, other, csv) = (dir.join("a.bin"), dir.join("b.bin"), dir.join("out.csv"));
        let tricky = "pá,ss\"wörd\n;=1";

        save(&file, login("https://a.test/login?x=1", "me", "old"))?;
        save(&file, login("https://a.test/other", "me", tricky))?;
        save(&file, login("https://b.test/", "you", "second"))?;
        assert_eq!(load(&file)?.len(), 2, "same site and user is updated, not duplicated");
        assert!(!String::from_utf8_lossy(&fs::read(&file)?).contains("second"), "file is encrypted");

        assert_eq!(export(&file, &csv)?, 2);
        assert!(fs::read_to_string(&csv)?.starts_with("name,url,username,password,note\n"));
        save(&other, login("https://b.test/", "you", "newer"))?;
        assert_eq!(import(&other, &csv)?, (1, 1));
        let logins = load(&other)?;
        assert_eq!(logins[0].password, "newer", "import must not overwrite");
        assert_eq!(logins[1].password, tricky);

        // Firefox: other columns, other order; Excel adds a byte order mark.
        fs::write(
            &csv,
            "\u{feff}\"url\",\"username\",\"password\",\"guid\"\n\"https://c.test\",\"u\",\"p\",\"{1}\"\n",
        )?;
        assert_eq!(import(&other, &csv)?, (1, 0));

        fs::write(&csv, "url,username,password\nhttps://d.test,u,p\nbroken\n")?;
        assert!(import(&other, &csv).is_err());
        assert_eq!(load(&other)?.len(), 3, "a broken CSV changes nothing");

        delete(&other, "https://c.test", "u")?;
        assert_eq!(load(&other)?.len(), 2);

        fs::write(&file, "damaged")?;
        assert!(save(&file, login("https://a.test", "me", "x")).is_err());
        assert_eq!(fs::read(&file)?, b"damaged", "an unreadable file is left alone");
        Ok(fs::remove_dir_all(&dir)?)
    }

    #[test]
    fn a_page_gets_only_its_own_logins() {
        assert!(fits("http://www.a.test/x", "https://a.test/login"));
        assert!(fits("https://a.test", "https://www.a.test"));
        assert!(fits("http://a.test:81", "http://a.test:81/x"));
        for (saved, page) in [
            ("https://a.test", "http://a.test"),
            ("https://a.test", "http://www.a.test"),
            ("https://a.test:8443", "https://a.test"),
            ("https://a.test", "https://www.a.test:8443"),
            ("https://a.test", "https://a.test.evil.test"),
            ("https://x.a.test", "https://a.test"),
            ("android://key@com.a.test/", "https://com.a.test"),
            ("", "https://a.test"),
        ] {
            assert!(!fits(saved, page), "{saved} on {page}");
        }
        let all = vec![
            login("http://a.test", "me", "old"),
            login("https://a.test", "me", "new"),
            login("https://www.a.test", "you", "x"),
        ];
        let here = for_page(all, "https://a.test/login");
        assert_eq!(here.iter().map(|login| &*login.password).collect::<Vec<_>>(), ["new", "x"]);
    }

    #[test]
    fn a_login_belongs_to_one_exact_site() {
        assert_eq!(site("https://a.test/login?next=/"), "https://a.test");
        for other in ["http://a.test", "https://a.test:8443", "https://a.test.evil.test", "https://x.a.test"]
        {
            assert_ne!(site(other), site("https://a.test"));
        }
    }
}
