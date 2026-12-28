//! Tells when a newer Moray is on GitHub, and fetches it when the user says so.

use std::{
    env,
    error::Error,
    fs,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use serde::Deserialize;
use windows::Win32::Security::Cryptography::{
    BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALG_HANDLE, BCRYPT_ECDSA_PUBLIC_P256_MAGIC, BCRYPT_FLAGS,
    BCRYPT_KEY_HANDLE, BCRYPT_SHA256_ALG_HANDLE, BCryptDestroyKey, BCryptHash, BCryptImportKeyPair,
    BCryptVerifySignature,
};

use crate::block::{download, is_fresh};

const LATEST: &str = "https://api.github.com/repos/horvathbarnabas05-design/moray/releases/latest";
/// Where the user can read about it and get it.
pub const PAGE: &str = "https://github.com/horvathbarnabas05-design/moray/releases/latest";
const FILES: &str = "https://github.com/horvathbarnabas05-design/moray/releases/download";
/// The public half of the key that `sign.mjs` signs the installers with.
const KEY: &[u8; 64] = include_bytes!("update.key");
/// A start asks too, unless the last answer is younger than this.
const CHECK_EVERY: Duration = Duration::from_secs(60 * 60);

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

/// Calls `ready` with the number of a newer version. `file` keeps the last answer.
pub fn watch(file: PathBuf, ready: impl Fn(String) + Send + 'static) {
    let latest = env::var("MORAY_UPDATE").map_or(LATEST.into(), |from| format!("{from}/latest")); // for the tests
    thread::spawn(move || {
        loop {
            if !is_fresh(&file, CHECK_EVERY)
                && let Err(error) = download(&latest, &file, |bytes| version(bytes).is_some())
            {
                eprintln!("update check: {error}"); // offline, or nothing is released yet
            }
            let latest = fs::read(&file).ok().and_then(|bytes| version(&bytes));
            if let Some(latest) = latest.filter(|latest| Some(*latest) > parse(env!("CARGO_PKG_VERSION"))) {
                ready(latest.map(|part| part.to_string()).join("."));
            }
            thread::sleep(CHECK_EVERY);
        }
    });
}

/// Returns the installer of that version, if it is really ours.
pub fn fetch(version: &str, dir: &Path) -> Result<PathBuf, Box<dyn Error>> {
    // For the tests. The signature is needed from there too.
    let from = env::var("MORAY_UPDATE").unwrap_or_else(|_| format!("{FILES}/v{version}"));
    let (setup, signature) = (dir.join("moray-setup.exe"), dir.join("moray-setup.exe.sig"));
    fs::create_dir_all(dir)?;
    download(&format!("{from}/moray-setup.exe.sig"), &signature, |bytes| bytes.len() == KEY.len())?;
    let signature = fs::read(signature)?;
    download(&format!("{from}/moray-setup.exe"), &setup, |bytes| is_ours(version, bytes, &signature))?;
    Ok(setup)
}

/// The version is signed too, or an old installer could pass for a new one.
fn is_ours(version: &str, setup: &[u8], signature: &[u8]) -> bool {
    let signed = [version.as_bytes(), b"\n", setup].concat();
    let length = 32u32; // of both halves of the key
    let key = [&BCRYPT_ECDSA_PUBLIC_P256_MAGIC.to_le_bytes()[..], &length.to_le_bytes(), KEY].concat();
    let (mut hash, mut handle) = ([0; 32], BCRYPT_KEY_HANDLE::default());
    // SAFETY: the algorithm handles are constants of Windows, the buffers outlive the calls,
    // and the key is used only if it was imported, and destroyed once.
    unsafe {
        if BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, &signed, &mut hash).is_err()
            || BCryptImportKeyPair(
                BCRYPT_ECDSA_P256_ALG_HANDLE,
                None,
                BCRYPT_ECCPUBLIC_BLOB,
                &mut handle,
                &key,
                0,
            )
            .is_err()
        {
            return false;
        }
        let valid = BCryptVerifySignature(handle, None, &hash, signature, BCRYPT_FLAGS(0)).is_ok();
        let _ = BCryptDestroyKey(handle);
        valid
    }
}

fn version(answer: &[u8]) -> Option<[u32; 3]> {
    parse(&serde_json::from_slice::<Release>(answer).ok()?.tag_name)
}

fn parse(version: &str) -> Option<[u32; 3]> {
    let parts: Option<Vec<u32>> =
        version.trim_start_matches('v').split('.').map(|part| part.parse().ok()).collect();
    parts?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_signature_for_that_version_counts() {
        let signature = b"\x46\x98\x54\xce\xff\x3e\xfb\x88\x7d\x25\xce\xae\x35\xa3\x9e\xce\x98\xc4\xa0\x4e\xa5\xb3\x1c\x4e\xa3\x82\x9c\x73\x24\x43\x4e\xaf\x46\x4a\x63\x79\xd8\xfe\xff\xc8\x8d\x5c\x09\x80\x42\x60\x43\x5d\x8f\x88\x47\xd0\x8c\xc1\xed\xdf\x73\x47\x08\x97\x7e\xa9\x06\xef";
        assert!(is_ours("0.0.0", b"Moray", signature));
        assert!(!is_ours("0.0.1", b"Moray", signature));
        assert!(!is_ours("0.0.0", b"moray", signature));
        assert!(!is_ours("0.0.0", b"Moray", &[0; 64]));
        assert!(!is_ours("0.0.0", b"Moray", b""));
    }

    #[test]
    fn versions_compare_as_numbers() {
        assert!(version(br#"{"tag_name":"v0.10.0","draft":false}"#) > parse("0.9.3"));
        assert!(parse(env!("CARGO_PKG_VERSION")).is_some());
        assert_eq!(version(br#"{"message":"Not Found"}"#), None);
        assert_eq!(parse("1.2.0-beta"), None, "test versions are not offered");
    }
}
