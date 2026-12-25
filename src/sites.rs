//! What the user chose for single sites: the zoom, and where not to offer to save a password, and
//! which ones stay light when all others are turned dark.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::block::host;

#[derive(Default, Deserialize, Serialize)]
#[serde(default)]
struct Choices {
    /// By host; 1.0 is left out.
    zoom: BTreeMap<String, f64>,
    /// As [`crate::passwords::site`] writes them.
    never_save: BTreeSet<String>,
    /// By host.
    light: BTreeSet<String>,
}

pub struct Sites {
    choices: Choices,
    /// `None` in a private window, which reads the choices but does not add to them.
    file: Option<PathBuf>,
}

impl Sites {
    /// A missing or damaged file means no choices.
    pub fn load(file: &Path, remember: bool) -> Self {
        let choices = fs::read(file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self { choices: choices.unwrap_or_default(), file: remember.then(|| file.into()) }
    }

    pub fn zoom(&self, page: &str) -> f64 {
        let zoom = host(page).and_then(|host| self.choices.zoom.get(&host).copied());
        zoom.filter(|zoom| (0.25..=5.0).contains(zoom)).unwrap_or(1.0)
    }

    pub fn set_zoom(&mut self, page: &str, zoom: f64) -> io::Result<()> {
        let Some(host) = host(page) else { return Ok(()) };
        if same_zoom(zoom, 1.0) {
            self.choices.zoom.remove(&host);
        } else {
            self.choices.zoom.insert(host, zoom);
        }
        self.save()
    }

    pub fn may_offer(&self, site: &str) -> bool {
        !self.choices.never_save.contains(site)
    }

    pub fn never_offer(&mut self, site: String) -> io::Result<()> {
        self.choices.never_save.insert(site);
        self.save()
    }

    pub fn stays_light(&self, page: &str) -> bool {
        host(page).is_some_and(|host| self.choices.light.contains(&host))
    }

    pub fn toggle_light(&mut self, page: &str) -> io::Result<()> {
        let Some(host) = host(page) else { return Ok(()) };
        if !self.choices.light.remove(&host) {
            self.choices.light.insert(host);
        }
        self.save()
    }

    fn save(&self) -> io::Result<()> {
        let Some(file) = &self.file else { return Ok(()) };
        let temporary = file.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(&self.choices)?)?;
        fs::rename(temporary, file)
    }
}

/// The engine rounds: it answers 1.1 with 1.100000023841858.
pub fn same_zoom(a: f64, b: f64) -> bool {
    (a - b).abs() < 0.005
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_belong_to_a_site_and_survive() {
        let file = std::env::temp_dir().join(format!("moray-sites-{}.json", std::process::id()));
        let mut sites = Sites::load(&file, true);
        sites.set_zoom("https://news.test/a", 1.5).unwrap();
        sites.set_zoom("https://other.test/", 1.25).unwrap();
        sites.set_zoom("https://other.test/b", 1.000_000_02).unwrap();
        sites.never_offer("https://bank.test".into()).unwrap();

        sites.toggle_light("https://news.test/a").unwrap();
        sites.toggle_light("https://other.test/a").unwrap();
        sites.toggle_light("https://other.test/b").unwrap();

        let mut private = Sites::load(&file, false);
        private.set_zoom("https://private.test/", 2.0).unwrap();
        assert_eq!(private.zoom("https://private.test/"), 2.0);

        let sites = Sites::load(&file, true);
        assert_eq!(sites.zoom("https://news.test/b"), 1.5);
        assert!(sites.stays_light("https://news.test/b") && !sites.stays_light("https://other.test/"));
        assert_eq!(sites.choices.zoom.len(), 1, "neither the usual size nor private choices are kept");
        assert!(!sites.may_offer("https://bank.test") && sites.may_offer("https://news.test"));

        fs::write(&file, r#"{"zoom":{"news.test":900}}"#).unwrap();
        assert_eq!(Sites::load(&file, true).zoom("https://news.test/"), 1.0);
        fs::remove_file(file).unwrap();
    }
}
