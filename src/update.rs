//! Tells when a newer Hellbender is on GitHub. Downloading it is up to the user.

use std::{fs, path::PathBuf, thread, time::Duration};

use serde::Deserialize;

use crate::block::{download, is_fresh};

const LATEST: &str = "https://api.github.com/repos/horvathbarnabas05-design/hellbender/releases/latest";
/// Where the user can read about it and get it.
pub const PAGE: &str = "https://github.com/horvathbarnabas05-design/hellbender/releases/latest";
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

#[derive(Deserialize)]
struct Release {
    tag_name: String,
}

/// Calls `ready` with the number of a newer version. `file` keeps the last answer for a day.
pub fn watch(file: PathBuf, ready: impl Fn(String) + Send + 'static) {
    thread::spawn(move || {
        loop {
            if !is_fresh(&file)
                && let Err(error) = download(LATEST, &file, |bytes| version(bytes).is_some())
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
    fn versions_compare_as_numbers() {
        assert!(version(br#"{"tag_name":"v0.10.0","draft":false}"#) > parse("0.9.3"));
        assert!(parse(env!("CARGO_PKG_VERSION")).is_some());
        assert_eq!(version(br#"{"message":"Not Found"}"#), None);
        assert_eq!(parse("1.2.0-beta"), None, "test versions are not offered");
    }
}
