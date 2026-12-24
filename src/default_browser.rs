//! Puts Hellbender on Windows' list of browsers, for the current user only.
//! Which one is the default is for the user to pick in Settings.

use std::path::Path;

use windows::{
    Win32::{
        Foundation::ERROR_FILE_NOT_FOUND,
        System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegDeleteTreeW, RegSetKeyValueW},
    },
    core::{HSTRING, Result},
};

const NAME: &str = "Hellbender";
const CLASS: &str = r"Software\Classes\HellbenderHTML";
const CLIENT: &str = r"Software\Clients\StartMenuInternet\Hellbender";
const APPLICATIONS: &str = r"Software\RegisteredApplications";

/// The page of Settings where the user can choose Hellbender.
pub const SETTINGS: &str = "ms-settings:defaultapps?registeredAppUser=Hellbender";

/// (key, value name, text); an empty name is the key's default value.
fn entries(exe: &str) -> Vec<(String, &'static str, String)> {
    let icon = format!("{exe},0");
    let mut entries = vec![
        (CLASS.into(), "", "Hellbender HTML".into()),
        (CLASS.into(), "URL Protocol", String::new()),
        (format!(r"{CLASS}\DefaultIcon"), "", icon.clone()),
        (format!(r"{CLASS}\shell\open\command"), "", format!("\"{exe}\" \"%1\"")),
        (CLIENT.into(), "", NAME.into()),
        (format!(r"{CLIENT}\DefaultIcon"), "", icon.clone()),
        (format!(r"{CLIENT}\shell\open\command"), "", format!("\"{exe}\"")),
        (format!(r"{CLIENT}\Capabilities"), "ApplicationName", NAME.into()),
        (format!(r"{CLIENT}\Capabilities"), "ApplicationDescription", "Könnyű böngésző alvó fülekkel".into()),
        (format!(r"{CLIENT}\Capabilities"), "ApplicationIcon", icon),
        (APPLICATIONS.into(), NAME, format!(r"{CLIENT}\Capabilities")),
    ];
    for (kind, name) in [
        ("URLAssociations", "http"),
        ("URLAssociations", "https"),
        ("FileAssociations", ".htm"),
        ("FileAssociations", ".html"),
    ] {
        entries.push((format!(r"{CLIENT}\Capabilities\{kind}"), name, "HellbenderHTML".into()));
    }
    entries
}

pub fn register(exe: &Path) -> Result<()> {
    for (key, name, text) in entries(&exe.display().to_string()) {
        set(&key, name, &text)?;
    }
    Ok(())
}

/// Writes one text into the current user's part of the registry.
pub fn set(key: &str, name: &str, text: &str) -> Result<()> {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let size = u32::try_from(size_of_val(text.as_slice())).expect("registry texts are short");
    // SAFETY: `text` is null-terminated, `size` is its length in bytes, and it outlives the call.
    unsafe {
        RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(text.as_ptr().cast()), size).ok()
    }
}

pub fn unregister() -> Result<()> {
    // SAFETY: every string is null-terminated and outlives its call.
    let results = unsafe {
        [
            RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(CLASS)),
            RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(CLIENT)),
            RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(APPLICATIONS), &HSTRING::from(NAME)),
        ]
    };
    results.into_iter().filter(|&result| result != ERROR_FILE_NOT_FOUND).try_for_each(|result| result.ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_link_stays_one_argument_and_every_association_has_a_class() {
        let entries = entries(r"C:\My apps\hellbender.exe");
        let command =
            entries.iter().find(|(key, ..)| *key == format!(r"{CLASS}\shell\open\command")).unwrap();
        assert_eq!(command.2, r#""C:\My apps\hellbender.exe" "%1""#);
        let linked = entries.iter().filter(|(key, ..)| key.ends_with("Associations"));
        assert!(
            linked.clone().count() == 4 && linked.clone().all(|(.., class)| CLASS.ends_with(class.as_str()))
        );
    }
}
