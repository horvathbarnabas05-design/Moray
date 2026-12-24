//! Keeps other sites' cookies away from the site that is open.
//!
//! WebView2 has no call for it, but its engine reads the choice from its own settings file when it
//! starts. So a change waits for the next start, and `tests/privacy.mjs` watches that it still works.

use std::{error::Error, fs, io::ErrorKind, path::Path, thread::sleep, time::Duration};

use serde_json::{Map, Value, json};

/// Must run before the engine starts. Pages on the `allowed` hosts still get such cookies.
pub fn set(data: &Path, block: bool, allowed: &[String]) -> Result<(), Box<dyn Error>> {
    let dir = data.join("EBWebView/Default");
    let file = dir.join("Preferences");
    let change = || -> Result<Option<Value>, Box<dyn Error>> {
        let old: Value = match fs::read(&file) {
            Ok(bytes) => serde_json::from_slice(&bytes)?,
            Err(error) if error.kind() == ErrorKind::NotFound => json!({}),
            Err(error) => return Err(error.into()),
        };
        let new = with_choice(old.clone(), block, allowed).ok_or("unexpected engine settings")?;
        Ok((new != old).then_some(new))
    };
    if change()?.is_none() {
        return Ok(());
    }
    // The engine of the last run writes the file once more on its way out, then its lock goes.
    let lock = data.join("EBWebView/lockfile");
    for _ in 0..100 {
        if !lock.exists() {
            break;
        }
        sleep(Duration::from_millis(20));
    }
    if let Some(new) = change()? {
        let temporary = dir.join("Preferences.moray");
        fs::create_dir_all(&dir)?;
        fs::write(&temporary, serde_json::to_vec(&new)?)?;
        fs::rename(temporary, &file)?;
    }
    Ok(())
}

/// `None` if the settings do not look as expected; they are better left alone then.
fn with_choice(mut settings: Value, block: bool, allowed: &[String]) -> Option<Value> {
    fn inner<'a>(map: &'a mut Map<String, Value>, key: &str) -> Option<&'a mut Map<String, Value>> {
        map.entry(key).or_insert_with(|| json!({})).as_object_mut()
    }
    let profile = inner(settings.as_object_mut()?, "profile")?;
    profile.insert("cookie_controls_mode".into(), json!(u8::from(block)));
    let exceptions = inner(inner(profile, "content_settings")?, "exceptions")?;
    // The first half is whose cookie it is, the second is the page that is open.
    let hosts = allowed.iter().map(|host| (format!("*,{host}"), json!({ "setting": 1 })));
    exceptions.insert("cookies".into(), hosts.collect());
    Some(settings)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_cookie_choice_changes() {
        let old = json!({ "a": 1.5, "profile": { "name": "x", "content_settings": { "exceptions": {
            "cookies": { "*,old.test": { "setting": 1 } }, "geolocation": { "b": 2 } } } } });
        let new = with_choice(old, true, &["news.test".into()]).unwrap();
        assert_eq!(
            new,
            json!({ "a": 1.5, "profile": { "name": "x", "cookie_controls_mode": 1, "content_settings": {
                "exceptions": { "cookies": { "*,news.test": { "setting": 1 } }, "geolocation": { "b": 2 } } } } })
        );
        assert_eq!(with_choice(json!({}), false, &[]).unwrap()["profile"]["cookie_controls_mode"], 0);
        assert_eq!(with_choice(json!({ "profile": 3 }), true, &[]), None);
    }
}
