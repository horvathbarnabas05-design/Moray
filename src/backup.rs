//! One file with what the user would miss on a new computer, locked with a password:
//! bookmarks, reading list, highlights, saved logins and choices. No history, no open tabs, no cookies.
//!
//! The file: `MAGIC`, 16 bytes of salt, 12 of nonce, 16 of tag, then JSON encrypted with AES-256-GCM.
//! The key comes from the password through PBKDF2.

use std::{collections::BTreeMap, error::Error, fs, path::Path};

use base64::{Engine, prelude::BASE64_STANDARD};
use serde::{Deserialize, Serialize};
use windows::Win32::Security::Cryptography::{
    BCRYPT_AES_GCM_ALG_HANDLE, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO, BCRYPT_FLAGS,
    BCRYPT_HMAC_SHA256_ALG_HANDLE, BCRYPT_KEY_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptDecrypt,
    BCryptDeriveKeyPBKDF2, BCryptDestroyKey, BCryptEncrypt, BCryptGenRandom, BCryptGenerateSymmetricKey,
};

use crate::{
    language::tr,
    passwords::{self, Login},
    store::{Kept, Store},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

const MAGIC: &[u8] = b"Moray backup 1\n";
/// What OWASP advises for SHA-256; takes a fraction of a second.
const ROUNDS: u64 = 600_000;
/// Taken as they are. Only these names are ever written back.
const FILES: [&str; 6] =
    ["settings.json", "keys.json", "sites.json", "hidden.json", "allowed-sites.txt", "background.jpg"];

/// No `Debug`: it holds passwords.
#[derive(Serialize, Deserialize)]
struct Backup {
    /// By name, as base64.
    files: BTreeMap<String, String>,
    logins: Vec<Login>,
    kept: Kept,
}

/// `data` is the folder of the profile.
pub fn save(data: &Path, logins: &Path, store: &Store, password: &str, to: &Path) -> Result<()> {
    let files = FILES.iter().filter_map(|name| Some((*name, fs::read(data.join(name)).ok()?)));
    let backup = Backup {
        files: files.map(|(name, bytes)| (name.into(), BASE64_STANDARD.encode(bytes))).collect(),
        logins: passwords::load(logins)?,
        kept: store.kept()?,
    };
    let temporary = to.with_extension("tmp");
    fs::write(&temporary, lock(&serde_json::to_vec(&backup)?, password)?)?;
    Ok(fs::rename(temporary, to)?) // an older backup is replaced by a whole one or not at all
}

/// Adds bookmarks, highlights and logins to those here, and replaces the files.
/// A wrong password or a damaged file changes nothing.
pub fn restore(data: &Path, logins: &Path, store: &Store, password: &str, from: &Path) -> Result<()> {
    let backup: Backup = serde_json::from_slice(&unlock(&fs::read(from)?, password)?)?;
    let decode = |name: &str| backup.files.get(name).map(|text| BASE64_STANDARD.decode(text));
    let files: Vec<_> = FILES
        .iter()
        .filter_map(|name| Some(decode(name)?.map(|bytes| (*name, bytes))))
        .collect::<std::result::Result<_, _>>()?;
    passwords::add(logins, backup.logins)?;
    store.take_back(&backup.kept)?;
    for (name, bytes) in files {
        let temporary = data.join("backup.tmp");
        fs::write(&temporary, bytes)?;
        fs::rename(temporary, data.join(name))?;
    }
    Ok(())
}

fn lock(plain: &[u8], password: &str) -> Result<Vec<u8>> {
    let mut random = [0; 28];
    // SAFETY: fills the buffer it is given.
    unsafe { BCryptGenRandom(None, &mut random, BCRYPT_USE_SYSTEM_PREFERRED_RNG).ok()? };
    let (salt, nonce) = random.split_at(16);
    let mut tag = [0; 16];
    let locked = crypt(plain, password, salt, nonce, &mut tag, true)?;
    Ok([MAGIC, &random, &tag, &locked].concat())
}

fn unlock(file: &[u8], password: &str) -> Result<Vec<u8>> {
    let body = file.strip_prefix(MAGIC).filter(|body| body.len() > 44);
    let body = body.ok_or_else(|| tr!("Ez nem Moray-mentés.", "This is not a Moray backup."))?;
    let (salt, nonce, mut tag) = (&body[..16], &body[16..28], body[28..44].try_into()?);
    crypt(&body[44..], password, salt, nonce, &mut tag, false).map_err(|_| {
        tr!("A jelszó nem jó, vagy a fájl sérült.", "The password is wrong, or the file is damaged.").into()
    })
}

/// Encrypting writes the tag, decrypting checks it.
fn crypt(
    data: &[u8],
    password: &str,
    salt: &[u8],
    nonce: &[u8],
    tag: &mut [u8; 16],
    encrypt: bool,
) -> Result<Vec<u8>> {
    let info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
        cbSize: size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
        dwInfoVersion: 1,
        pbNonce: nonce.as_ptr().cast_mut(),
        cbNonce: nonce.len() as u32,
        pbTag: tag.as_mut_ptr(),
        cbTag: tag.len() as u32,
        ..Default::default()
    };
    let info = Some((&raw const info).cast());
    let (mut key, mut handle) = ([0; 32], BCRYPT_KEY_HANDLE::default());
    let (mut output, mut length) = (vec![0; data.len()], 0);
    // SAFETY: the algorithm handles are constants of Windows; `info` and all that it points to outlive
    // the calls, which only read the nonce; the output is as long as the input, as this mode needs;
    // the key is used only if it was made, and destroyed once.
    unsafe {
        let (prf, password) = (BCRYPT_HMAC_SHA256_ALG_HANDLE, Some(password.as_bytes()));
        BCryptDeriveKeyPBKDF2(prf, password, Some(salt), ROUNDS, &mut key, 0).ok()?;
        BCryptGenerateSymmetricKey(BCRYPT_AES_GCM_ALG_HANDLE, &mut handle, None, &key, 0).ok()?;
        let (data, output, none) = (Some(data), Some(&mut output[..]), BCRYPT_FLAGS(0));
        let done = if encrypt {
            BCryptEncrypt(handle, data, info, None, output, &mut length, none)
        } else {
            BCryptDecrypt(handle, data, info, None, output, &mut length, none)
        };
        let _ = BCryptDestroyKey(handle);
        done.ok()?;
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The expected values come from Node's `pbkdf2Sync` and `aes-256-gcm`.
    #[test]
    fn others_can_read_the_format() {
        let (salt, nonce) = ([1; 16], [2; 12]);
        let mut tag = [0; 16];
        let locked = crypt(b"Moray", "jelsz\u{f3}", &salt, &nonce, &mut tag, true).unwrap();
        let hex = |bytes: &[u8]| bytes.iter().map(|byte| format!("{byte:02x}")).collect::<String>();
        assert_eq!(
            (hex(&locked).as_str(), hex(&tag).as_str()),
            ("09cf108a6a", "112d45fa71ddc16faaf5a31c028a39d3")
        );
    }

    #[test]
    fn only_the_password_opens_an_untouched_file() {
        let file = lock(b"secret", "right").unwrap();
        assert_ne!(file, lock(b"secret", "right").unwrap(), "salt and nonce are new each time");
        assert_eq!(unlock(&file, "right").unwrap(), b"secret");
        assert!(unlock(&file, "wrong").is_err());
        for at in [0, 20, 35, 50, file.len() - 1] {
            let mut damaged = file.clone();
            damaged[at] ^= 1;
            assert!(unlock(&damaged, "right").is_err(), "byte {at}");
        }
        assert!(unlock(&file[..40], "right").is_err() && unlock(b"", "right").is_err());
    }
}
