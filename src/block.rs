//! Ad and tracker blocking with Brave's engine and public filter lists.

use std::{
    cell::RefCell,
    collections::BTreeSet,
    error::Error,
    fs,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use adblock::{Engine, lists::FilterSet, lists::ParseOptions, request::Request};
use url::Url;
use windows::{Win32::System::Com::Urlmon::URLDownloadToFileW, core::HSTRING};

const LISTS: [(&str, &str); 3] = [
    ("easylist.txt", "https://easylist.to/easylist/easylist.txt"),
    ("easyprivacy.txt", "https://easylist.to/easylist/easyprivacy.txt"),
    ("hufilter.txt", "https://cdn.jsdelivr.net/gh/hufilter/hufilter@gh-pages/hufilter.txt"),
];
const MAX_AGE: Duration = Duration::from_secs(24 * 60 * 60);
const CHECK_EVERY: Duration = Duration::from_secs(10 * 60);

pub struct Blocker {
    /// `None` until the lists are read; nothing is blocked before that.
    engine: RefCell<Option<Engine>>,
    /// Hosts where the user switched blocking off, one per line in the file.
    allowed: RefCell<BTreeSet<String>>,
    allowed_file: PathBuf,
    /// Whether changes to `allowed` outlive this window.
    remember: bool,
}

impl Blocker {
    pub fn new(allowed_file: PathBuf, remember: bool) -> Self {
        let allowed = fs::read_to_string(&allowed_file).unwrap_or_default();
        let allowed = RefCell::new(allowed.lines().map(str::to_owned).collect());
        Self { engine: RefCell::new(None), allowed, allowed_file, remember }
    }

    pub fn set_engine(&self, engine: Engine) {
        *self.engine.borrow_mut() = Some(engine);
    }

    /// `kind` is a request type as filter lists name it, such as "script".
    pub fn blocks(&self, url: &str, page: &str, kind: &str) -> bool {
        let engine = self.engine.borrow();
        let (Some(engine), true) = (&*engine, self.is_on(page)) else { return false };
        // An address the engine cannot parse is let through.
        Request::new(url, page, kind, "get")
            .is_ok_and(|request| engine.check_network_request(&request).should_block())
    }

    pub fn is_on(&self, page: &str) -> bool {
        host(page).is_none_or(|host| !self.allowed.borrow().contains(&host))
    }

    pub fn allowed(&self) -> Vec<String> {
        self.allowed.borrow().iter().cloned().collect()
    }

    pub fn toggle(&self, page: &str) -> Result<(), Box<dyn Error>> {
        let Some(host) = host(page) else { return Ok(()) };
        let mut allowed = self.allowed.borrow_mut();
        if !allowed.remove(&host) {
            allowed.insert(host);
        }
        if !self.remember {
            return Ok(());
        }
        let lines: Vec<&str> = allowed.iter().map(String::as_str).collect();
        Ok(fs::write(&self.allowed_file, lines.join("\n"))?)
    }

    /// Takes the ads out of YouTube's own data, except on hosts where the user allowed them.
    pub fn youtube_script(&self) -> String {
        let youtube =
            |host: &&String| host.ends_with("youtube.com") || host.ends_with("youtube-nocookie.com");
        let allowed: Vec<String> = self.allowed.borrow().iter().filter(youtube).cloned().collect();
        format!(
            "if (/(^|\\.)youtube(-nocookie)?\\.com$/.test(location.hostname) && !{allowed:?}.includes(location.hostname)) {{\n{}}}",
            include_str!("../ui/youtube.js")
        )
    }

    /// CSS that hides what the lists name for this site.
    pub fn site_css(&self, page: &str) -> String {
        let engine = self.engine.borrow();
        let (Some(engine), true) = (&*engine, self.is_on(page)) else { return String::new() };
        css(engine.url_cosmetic_resources(page).hide_selectors)
    }

    /// CSS for the general rules that match the classes and ids on this page.
    pub fn names_css(&self, page: &str, classes: &[String], ids: &[String]) -> String {
        let engine = self.engine.borrow();
        let (Some(engine), true) = (&*engine, self.is_on(page)) else { return String::new() };
        let site = engine.url_cosmetic_resources(page);
        if site.generichide {
            return String::new();
        }
        css(engine.hidden_class_id_selectors(classes, ids, &site.exceptions))
    }
}

/// One rule per selector: a browser drops a whole rule if any selector in it is bad.
pub fn css(selectors: impl IntoIterator<Item = String>) -> String {
    selectors.into_iter().map(|selector| selector + "{display:none!important}").collect()
}

pub fn host(page: &str) -> Option<String> {
    Url::parse(page).ok()?.host_str().map(str::to_owned)
}

/// Calls `ready` with an engine from the stored lists, then again after each update.
pub fn keep_updated(dir: PathBuf, ready: impl Fn(Engine) + Send + 'static) {
    thread::spawn(move || {
        if let Err(error) = fs::create_dir_all(&dir) {
            eprintln!("filter folder: {error}");
        }
        if let Some(engine) = build(&dir) {
            ready(engine);
        }
        loop {
            let mut changed = false;
            for (name, url) in LISTS {
                let file = dir.join(name);
                if is_fresh(&file) {
                    continue;
                }
                match download(url, &file, |bytes| bytes.starts_with(b"[Adblock")) {
                    Ok(()) => changed = true,
                    Err(error) => eprintln!("{name}: {error}"), // keep the old list, retry later
                }
            }
            if changed && let Some(engine) = build(&dir) {
                ready(engine);
            }
            thread::sleep(CHECK_EVERY);
        }
    });
}

/// Downloaded within a day.
pub fn is_fresh(file: &Path) -> bool {
    let modified = fs::metadata(file).and_then(|data| data.modified());
    modified.is_ok_and(|time| time.elapsed().is_ok_and(|age| age < MAX_AGE))
}

/// Replaces `file` if what arrives is `valid`.
pub fn download(url: &str, file: &Path, valid: impl Fn(&[u8]) -> bool) -> Result<(), Box<dyn Error>> {
    // Another window may be downloading the same file.
    let temporary = file.with_extension(format!("{}.tmp", std::process::id()));
    // SAFETY: both strings are null-terminated and outlive this blocking call.
    unsafe {
        URLDownloadToFileW(None, &HSTRING::from(url), &HSTRING::from(temporary.as_path()), 0, None)?;
    }
    // A Wi-Fi login page or error page must not replace a working file.
    if !valid(&fs::read(&temporary)?) {
        fs::remove_file(&temporary)?;
        return Err("not what was expected".into());
    }
    Ok(fs::rename(&temporary, file)?)
}

fn build(dir: &Path) -> Option<Engine> {
    let mut filters = FilterSet::new(false);
    let mut found = false;
    for (name, _) in LISTS {
        if let Ok(text) = fs::read_to_string(dir.join(name)) {
            filters.add_filter_list(text, ParseOptions::default());
            found = true;
        }
    }
    found.then(|| Engine::new_with_filter_set(filters))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_decide_and_the_user_can_overrule_them() -> Result<(), Box<dyn Error>> {
        let dir = std::env::temp_dir().join(format!("hellbender-block-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("easylist.txt"),
            "[Adblock Plus 2.0]\n||ads.test^$third-party\n@@||ads.test/ok.js\n/frame-ad.$subdocument\n\
             ##.banner\nnews.test##.promo\nquiet.test#@#.banner\n",
        )?;
        let (page, ad) = ("https://news.test/a", "https://cdn.ads.test/x.js");
        let blocker = Blocker::new(dir.join("allowed.txt"), true);
        assert!(!blocker.blocks(ad, page, "script"), "nothing is blocked before the lists load");
        blocker.set_engine(build(&dir).ok_or("no engine")?);

        assert!(blocker.blocks(ad, page, "script"));
        assert!(!blocker.blocks("https://ads.test/ok.js", page, "script"), "exception rule");
        assert!(!blocker.blocks("https://ads.test/x.js", "https://ads.test/", "script"), "own site");
        assert!(!blocker.blocks("https://news.test/x.js", page, "script"));
        assert!(blocker.blocks("https://news.test/frame-ad.html", page, "subdocument"));
        assert!(!blocker.blocks("https://news.test/frame-ad.html", page, "document"));
        assert!(!blocker.blocks("garbage", page, "script") && !blocker.blocks(ad, "about:blank", "script"));

        let names = ["banner".to_owned(), "text".to_owned()];
        assert_eq!(blocker.site_css(page), ".promo{display:none!important}");
        assert_eq!(blocker.names_css(page, &names, &[]), ".banner{display:none!important}");
        assert_eq!(blocker.names_css("https://quiet.test/", &names, &[]), "");

        blocker.toggle("https://www.youtube.com/watch?v=1")?;
        assert!(blocker.youtube_script().contains(r#"!["www.youtube.com"].includes"#));
        blocker.toggle("https://www.youtube.com/")?;

        blocker.toggle(page)?;
        assert!(!blocker.blocks(ad, page, "script") && blocker.site_css(page).is_empty());
        assert!(blocker.is_on("https://other.test/"));
        let private = Blocker::new(dir.join("allowed.txt"), false);
        assert!(!private.is_on(page), "remembered after a restart");
        private.toggle("https://secret.test/")?;
        assert!(!private.is_on("https://secret.test/"));
        assert!(
            !fs::read_to_string(dir.join("allowed.txt"))?.contains("secret"),
            "a private window leaves no trace"
        );
        blocker.toggle(page)?;
        assert!(blocker.blocks(ad, page, "script"));
        Ok(fs::remove_dir_all(&dir)?)
    }
}
