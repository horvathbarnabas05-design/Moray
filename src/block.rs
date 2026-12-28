//! Ad and tracker blocking with Brave's engine and public filter lists.

use std::{
    cell::RefCell,
    collections::BTreeSet,
    error::Error,
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{RecvTimeoutError, Sender, channel},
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
/// Hides the windows that ask about cookies. The answer stays unsaid.
const COOKIE_LIST: (&str, &str) = ("cookies.txt", "https://secure.fanboy.co.nz/fanboy-cookiemonster_ubo.txt");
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
        let blocker =
            Self { engine: RefCell::new(None), allowed: RefCell::default(), allowed_file, remember };
        blocker.reload();
        blocker
    }

    /// Reads the file again, after a backup replaced it.
    pub fn reload(&self) {
        let allowed = fs::read_to_string(&self.allowed_file).unwrap_or_default();
        *self.allowed.borrow_mut() = allowed.lines().map(str::to_owned).collect();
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
        let site = engine.url_cosmetic_resources(page);
        let mut css = css(site.hide_selectors);
        css.extend(site.procedural_actions.iter().filter_map(|rule| style(rule)));
        css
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

/// Rules that restyle instead of hiding, such as one that lets a page scroll again.
/// Those that need more than CSS are left out.
fn style(rule: &str) -> Option<String> {
    let rule: serde_json::Value = serde_json::from_str(rule).ok()?;
    let [selector] = rule["selector"].as_array()?.as_slice() else { return None };
    let is = |part: &serde_json::Value, kind| part["type"].as_str() == Some(kind);
    if !is(selector, "css-selector") || !is(&rule["action"], "style") {
        return None;
    }
    let (selector, style) = (selector["arg"].as_str()?, rule["action"]["arg"].as_str()?);
    // A list may restyle, not load anything.
    let harmless = !style.contains(['{', '}', '\\']) && !style.to_lowercase().contains("url(");
    harmless.then(|| format!("{selector}{{{style}}}"))
}

/// One rule per selector: a browser drops a whole rule if any selector in it is bad.
pub fn css(selectors: impl IntoIterator<Item = String>) -> String {
    selectors.into_iter().map(|selector| selector + "{display:none!important}").collect()
}

pub fn host(page: &str) -> Option<String> {
    Url::parse(page).ok()?.host_str().map(str::to_owned)
}

/// Whether both belong to the same registered site, such as `m.news.co.uk` and `www.news.co.uk`.
pub fn same_site(page: &str, host: &str) -> bool {
    Request::new(&format!("https://{host}/"), page, "other", "get")
        .is_ok_and(|request| !request.is_third_party)
}

/// Calls `ready` with an engine from the stored lists, then again after each update.
/// `hide_notices` adds the list against cookie notices; what is sent to the result changes that.
pub fn keep_updated(
    dir: PathBuf,
    mut hide_notices: bool,
    ready: impl Fn(Engine) + Send + 'static,
) -> Sender<bool> {
    let (sender, changes) = channel();
    thread::spawn(move || {
        if let Err(error) = fs::create_dir_all(&dir) {
            eprintln!("filter folder: {error}");
        }
        if let Some(engine) = build(&dir, hide_notices) {
            ready(engine);
        }
        loop {
            let mut changed = false;
            for (name, url) in lists(hide_notices) {
                let file = dir.join(name);
                if is_fresh(&file, MAX_AGE) {
                    continue;
                }
                match download(url, &file, |bytes| bytes.starts_with(b"[Adblock")) {
                    Ok(()) => changed = true,
                    Err(error) => eprintln!("{name}: {error}"), // keep the old list, retry later
                }
            }
            if changed && let Some(engine) = build(&dir, hide_notices) {
                ready(engine);
            }
            match changes.recv_timeout(CHECK_EVERY) {
                Ok(choice) => {
                    hide_notices = choice;
                    if let Some(engine) = build(&dir, hide_notices) {
                        ready(engine);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });
    sender
}

fn lists(hide_notices: bool) -> impl Iterator<Item = (&'static str, &'static str)> {
    LISTS.into_iter().chain(hide_notices.then_some(COOKIE_LIST))
}

/// Downloaded within that time.
pub fn is_fresh(file: &Path, max_age: Duration) -> bool {
    let modified = fs::metadata(file).and_then(|data| data.modified());
    modified.is_ok_and(|time| time.elapsed().is_ok_and(|age| age < max_age))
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

fn build(dir: &Path, hide_notices: bool) -> Option<Engine> {
    let mut filters = FilterSet::new(false);
    let mut found = false;
    for (name, _) in lists(hide_notices) {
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
    fn a_site_is_what_somebody_registered() {
        let page = "https://www.news.co.uk/a";
        assert!(same_site(page, "news.co.uk") && same_site(page, "m.news.co.uk"));
        assert!(
            !same_site(page, "shop.co.uk") && !same_site(page, "co.uk") && !same_site(page, "badnews.co.uk")
        );
        assert!(
            same_site("http://127.0.0.1:80/", "127.0.0.1") && !same_site("http://127.0.0.1/", "10.0.0.1")
        );
        assert!(!same_site(page, "") && !same_site("about:blank", "news.co.uk"));
    }

    #[test]
    fn lists_decide_and_the_user_can_overrule_them() -> Result<(), Box<dyn Error>> {
        let dir = std::env::temp_dir().join(format!("moray-block-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        fs::write(
            dir.join("easylist.txt"),
            "[Adblock Plus 2.0]\n||ads.test^$third-party\n@@||ads.test/ok.js\n/frame-ad.$subdocument\n\
             ##.banner\nnews.test##.promo\nquiet.test#@#.banner\n",
        )?;
        let (page, ad) = ("https://news.test/a", "https://cdn.ads.test/x.js");
        let blocker = Blocker::new(dir.join("allowed.txt"), true);
        assert!(!blocker.blocks(ad, page, "script"), "nothing is blocked before the lists load");
        blocker.set_engine(build(&dir, false).ok_or("no engine")?);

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

        fs::write(
            dir.join("cookies.txt"),
            "[Adblock Plus 2.0]\nnews.test##.consent\nnews.test##body:style(overflow: auto !important)\n\
             news.test##p:style(background: url(https://spy.test/) !important)\n",
        )?;
        blocker.set_engine(build(&dir, true).ok_or("no engine")?);
        let css = blocker.site_css(page);
        assert!(css.contains(".consent{display:none!important}"));
        assert!(css.contains("body{overflow: auto !important}") && !css.contains("spy"), "{css}");
        blocker.set_engine(build(&dir, false).ok_or("no engine")?);
        assert!(!blocker.site_css(page).contains("consent"));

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
