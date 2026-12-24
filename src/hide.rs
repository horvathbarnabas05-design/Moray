//! Page elements that the user chose to hide, by site.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use crate::block::{css, host};

pub struct Hidden {
    /// CSS selectors by host, the latest last.
    sites: BTreeMap<String, Vec<String>>,
    /// `None` in a private window, which reads the choices but does not add to them.
    file: Option<PathBuf>,
}

impl Hidden {
    /// A missing or damaged file means nothing is hidden.
    pub fn load(file: &Path, remember: bool) -> Self {
        let sites = fs::read(file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self { sites: sites.unwrap_or_default(), file: remember.then(|| file.into()) }
    }

    pub fn css(&self, page: &str) -> String {
        css(self.on(page).iter().cloned())
    }

    pub fn count(&self, page: &str) -> usize {
        self.on(page).len()
    }

    /// The selector comes from the page, so it must not be able to be more than one.
    pub fn add(&mut self, page: &str, selector: String) -> io::Result<()> {
        let Some(host) = host(page) else { return Ok(()) };
        if selector.is_empty() || selector.len() > 1000 || selector.contains(['{', '}']) {
            return Ok(());
        }
        let list = self.sites.entry(host).or_default();
        if !list.contains(&selector) {
            list.push(selector);
        }
        self.save()
    }

    /// Shows the element again that was hidden last, or all of them.
    pub fn restore(&mut self, page: &str, all: bool) -> io::Result<()> {
        let Some(host) = host(page) else { return Ok(()) };
        if let Some(list) = self.sites.get_mut(&host) {
            list.pop();
            if all || list.is_empty() {
                self.sites.remove(&host);
            }
        }
        self.save()
    }

    fn on(&self, page: &str) -> &[String] {
        host(page).and_then(|host| self.sites.get(&host)).map_or(&[], Vec::as_slice)
    }

    fn save(&self) -> io::Result<()> {
        let Some(file) = &self.file else { return Ok(()) };
        let temporary = file.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(&self.sites)?)?;
        fs::rename(temporary, file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_belong_to_a_site_and_can_be_taken_back() {
        let file = std::env::temp_dir().join(format!("hellbender-hidden-{}.json", std::process::id()));
        let (page, other) = ("https://news.test/a", "https://other.test/");
        let mut hidden = Hidden::load(&file, true);
        for selector in ["#promo", "div.box", "#promo", "", "x{}body"] {
            hidden.add(page, selector.into()).unwrap();
        }
        let mut hidden = Hidden::load(&file, true);
        assert_eq!(hidden.css(page), "#promo{display:none!important}div.box{display:none!important}");
        assert_eq!((hidden.css(other).as_str(), hidden.count(page)), ("", 2));

        let mut private = Hidden::load(&file, false);
        private.add(other, "p".into()).unwrap();
        assert_eq!((private.count(other), Hidden::load(&file, true).count(other)), (1, 0));

        hidden.restore(page, false).unwrap();
        assert_eq!(hidden.css(page), "#promo{display:none!important}");
        hidden.add(page, "p".into()).unwrap();
        hidden.restore(page, true).unwrap();
        assert_eq!(Hidden::load(&file, true).count(page), 0);
        fs::remove_file(file).unwrap();
    }
}
