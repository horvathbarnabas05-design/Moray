//! Reads the bookmarks of the Chrome installed for this user. Changes nothing there.

use std::{error::Error, fs, path::Path};

use serde_json::Value;

/// (address, title) of the web pages bookmarked in any profile. Folders are not kept.
pub fn bookmarks(user_data: &Path) -> Result<Vec<(String, String)>, Box<dyn Error>> {
    let mut found = Vec::new();
    for profile in fs::read_dir(user_data)? {
        // The second file holds the bookmarks kept in the Google account.
        for name in ["Bookmarks", "AccountBookmarks"] {
            // Most folders here are not profiles and have neither.
            if let Ok(text) = fs::read(profile.as_ref().map_err(|e| e.to_string())?.path().join(name)) {
                let file: Value = serde_json::from_slice(&text)?;
                file["roots"].as_object().into_iter().flat_map(|roots| roots.values()).for_each(|root| {
                    collect(root, &mut found);
                });
            }
        }
    }
    Ok(found)
}

/// Depth is bounded: serde_json refuses files nested deeper than 128 levels.
fn collect(node: &Value, found: &mut Vec<(String, String)>) {
    if let Some(url) = node["url"].as_str()
        && crate::store::is_web(url)
    {
        found.push((url.to_owned(), node["name"].as_str().unwrap_or_default().to_owned()));
    }
    for child in node["children"].as_array().into_iter().flatten() {
        collect(child, found);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_web_bookmarks_in_every_profile_and_folder() -> Result<(), Box<dyn Error>> {
        let dir = std::env::temp_dir().join(format!("hellbender-chrome-{}", std::process::id()));
        for folder in ["Default", "Profile 1", "Crashpad"] {
            fs::create_dir_all(dir.join(folder))?;
        }
        fs::write(
            dir.join("Default/Bookmarks"),
            r#"{"checksum":"x","roots":{"bookmark_bar":{"type":"folder","name":"Bar","children":[
                {"type":"url","name":"Á","url":"https://a.test/"},
                {"type":"folder","name":"F","children":[{"type":"url","name":"B","url":"http://b.test/"}]},
                {"type":"url","name":"js","url":"javascript:alert(1)"}]},
                "other":{"type":"folder","children":[]},"sync_transaction_version":"1"},"version":1}"#,
        )?;
        fs::write(
            dir.join("Profile 1/AccountBookmarks"),
            r#"{"roots":{"other":{"children":[{"type":"url","name":"C","url":"https://c.test/"}]}}}"#,
        )?;
        let mut found = bookmarks(&dir)?;
        found.sort();
        let expected = [("http://b.test/", "B"), ("https://a.test/", "Á"), ("https://c.test/", "C")];
        assert_eq!(found, expected.map(|(url, title)| (url.to_owned(), title.to_owned())));

        fs::write(dir.join("Default/Bookmarks"), "damaged")?;
        assert!(bookmarks(&dir).is_err());
        assert!(bookmarks(&dir.join("missing")).is_err());
        Ok(fs::remove_dir_all(&dir)?)
    }
}
