//! What the user can choose, kept in a small JSON file.

use std::{fs, io, path::Path, time::Duration};

use serde::{Deserialize, Serialize};

use crate::{language::Language, tabs::Limits};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Search {
    #[default]
    Google,
    DuckDuckGo,
    Bing,
    Brave,
}

impl Search {
    /// The results page; it takes the query as `q`.
    pub fn page(self) -> &'static str {
        match self {
            Self::Google => "https://www.google.com/search",
            Self::DuckDuckGo => "https://duckduckgo.com/",
            Self::Bing => "https://www.bing.com/search",
            Self::Brave => "https://search.brave.com/search",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    /// Follows Windows.
    #[default]
    Auto,
    Light,
    Dark,
}

/// Where the tabs are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// In a row of their own, under the address.
    #[default]
    Separate,
    /// Beside the address, which lies on the open tab.
    Compact,
    /// In a column on the left.
    Vertical,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Font {
    #[default]
    Serif,
    Sans,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Paper {
    /// Light or dark, as the theme is.
    #[default]
    Auto,
    Light,
    Sepia,
    Dark,
}

/// How the reader view looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Reader {
    /// Of the letters, in pixels.
    pub size: u8,
    pub font: Font,
    pub paper: Paper,
}

impl Default for Reader {
    fn default() -> Self {
        Self { size: 20, font: Font::default(), paper: Paper::default() }
    }
}

impl Reader {
    /// What a page says about it can be anything.
    pub fn from_page(said: serde_json::Value) -> Option<Self> {
        let look: Self = serde_json::from_value(said).ok()?;
        Some(Self { size: look.size.clamp(16, 30), ..look })
    }
}

/// Which parts of the start page show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct StartParts {
    pub favourites: bool,
    pub later: bool,
    pub watched: bool,
    pub closed: bool,
    pub recent: bool,
    pub report: bool,
}

impl Default for StartParts {
    fn default() -> Self {
        Self { favourites: true, later: true, watched: true, closed: true, recent: true, report: true }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Settings {
    pub language: Language,
    pub search: Search,
    pub theme: Theme,
    pub layout: Layout,
    /// Minutes until a background tab sleeps; 0 means never.
    pub sleep: u32,
    /// They sleep sooner while memory is short or the computer runs on battery.
    pub smart_sleep: bool,
    /// Background tabs give their memory back within minutes, whatever the two above say.
    pub saver: bool,
    /// Other sites' cookies are kept away; see `cookies.rs`.
    pub block_cookies: bool,
    /// The windows that ask about cookies stay out of sight.
    pub hide_notices: bool,
    /// Every site is told not to sell or share what it learns: the Global Privacy Control.
    pub no_sale: bool,
    /// Pulling down at the top of a page loads it again.
    pub pull_refresh: bool,
    /// Light pages are turned dark, except where the user does not want it; see `sites.rs`.
    pub dark_pages: bool,
    /// The bar takes the colour of the site.
    pub tint: bool,
    /// Pressing Ctrl twice opens the quick search.
    pub double_ctrl: bool,
    /// Ask for the place of every download.
    pub ask_where: bool,
    pub start: StartParts,
    pub reader: Reader,
    /// The column of tabs shows their titles too.
    pub wide_side: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            search: Search::default(),
            theme: Theme::default(),
            layout: Layout::default(),
            sleep: 5,
            smart_sleep: true,
            saver: false,
            block_cookies: true,
            hide_notices: true,
            no_sale: true,
            pull_refresh: true,
            dark_pages: false,
            tint: true,
            double_ctrl: true,
            ask_where: false,
            start: StartParts::default(),
            reader: Reader::default(),
            wide_side: false,
        }
    }
}

impl Settings {
    /// A missing or damaged file means the defaults: settings must not stop the browser.
    pub fn load(path: &Path) -> Self {
        fs::read(path).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
    }

    pub fn save(self, path: &Path) -> io::Result<()> {
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec_pretty(&self)?)?;
        fs::rename(temporary, path)
    }

    /// A sleeping tab is released after six times as long: 5 minutes, then 30.
    /// A fifth of that is enough while the computer is `strained`.
    /// `MORAY_REST=2,6` sets both in seconds instead, for tests and measurements.
    pub fn limits(self, strained: bool) -> Limits {
        let custom = std::env::var("MORAY_REST").ok().and_then(|text| {
            let (sleep, release) = text.split_once(',')?;
            let seconds = |text: &str| text.trim().parse().ok().map(Duration::from_secs);
            Some(Limits { sleep: seconds(sleep)?, release: seconds(release)? })
        });
        custom.unwrap_or_else(|| {
            if self.saver {
                return Limits { sleep: Duration::from_secs(60), release: Duration::from_secs(3 * 60) };
            }
            let sleep = match self.sleep {
                0 => Duration::MAX,
                minutes if strained && self.smart_sleep => {
                    Duration::from_secs((u64::from(minutes) * 12).max(60))
                }
                minutes => Duration::from_secs(u64::from(minutes) * 60),
            };
            Limits { sleep, release: sleep.saturating_mul(6) }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choices_survive_a_restart_and_damage_means_the_defaults() {
        let file = std::env::temp_dir().join(format!("moray-settings-{}.json", std::process::id()));
        assert_eq!(Settings::load(&file), Settings::default());
        let chosen = Settings {
            language: Language::English,
            search: Search::DuckDuckGo,
            theme: Theme::Dark,
            layout: Layout::Compact,
            sleep: 0,
            smart_sleep: false,
            saver: true,
            block_cookies: false,
            hide_notices: false,
            no_sale: false,
            pull_refresh: false,
            dark_pages: true,
            tint: false,
            double_ctrl: false,
            ask_where: true,
            start: StartParts { recent: false, ..StartParts::default() },
            reader: Reader { size: 26, font: Font::Sans, paper: Paper::Sepia },
            wide_side: true,
        };
        chosen.save(&file).unwrap();
        assert_eq!(Settings::load(&file), chosen);
        fs::write(&file, r#"{"theme":"light"}"#).unwrap();
        assert_eq!(Settings::load(&file), Settings { theme: Theme::Light, ..Settings::default() });
        fs::write(&file, "damaged").unwrap();
        assert_eq!(Settings::load(&file), Settings::default());
        fs::remove_file(file).unwrap();
    }

    #[test]
    fn a_page_cannot_make_the_reader_unreadable() {
        let from = |said| Reader::from_page(said);
        assert_eq!(from(serde_json::json!({ "size": 255 })), Some(Reader { size: 30, ..Reader::default() }));
        assert_eq!(from(serde_json::json!({ "size": 20, "paper": "pink" })), None);
        assert_eq!(from(serde_json::json!("closed")), None);
    }

    #[test]
    fn zero_minutes_means_never() {
        let limits = |sleep| Settings { sleep, ..Settings::default() }.limits(false);
        assert_eq!(limits(5).release, Duration::from_secs(30 * 60));
        assert_eq!((limits(0).sleep, limits(0).release), (Duration::MAX, Duration::MAX));
    }

    #[test]
    fn the_saver_beats_the_other_choices() {
        for (sleep, strained) in [(0, false), (60, true)] {
            let limits = Settings { sleep, saver: true, ..Settings::default() }.limits(strained);
            assert_eq!((limits.sleep, limits.release), (Duration::from_secs(60), Duration::from_secs(180)));
        }
    }

    #[test]
    fn a_strained_computer_waits_less() {
        let sleep =
            |sleep, smart_sleep| Settings { sleep, smart_sleep, ..Settings::default() }.limits(true).sleep;
        assert_eq!(sleep(15, true), Duration::from_secs(3 * 60));
        assert_eq!(sleep(2, true), Duration::from_secs(60));
        assert_eq!(sleep(15, false), Duration::from_secs(15 * 60));
        assert_eq!(sleep(0, true), Duration::MAX);
    }
}
