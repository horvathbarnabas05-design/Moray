//! The keyboard shortcuts. The user can change most of them; what differs from ours is kept in a small JSON file.

use std::{
    cell::Cell,
    collections::BTreeMap,
    fmt, fs, io,
    path::Path,
    str::FromStr,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    NewTab,
    ReopenTab,
    PrivateWindow,
    CloseTab,
    FocusAddress,
    Bookmark,
    Overview,
    History,
    Bookmarks,
    Downloads,
    Settings,
    Reader,
    Split,
    Print,
    /// Only the page, without our bar.
    Bare,
    /// The quick search over the page.
    Palette,
    /// To 100%; the engine's own Ctrl+0 goes back to what we set.
    ResetZoom,
    /// 1 to 8 by place, 9 for the last one.
    Tab(u8),
    Cycle {
        forward: bool,
    },
}

/// Those that can be changed: the name in the file and in `ui/index.html`, and our own choice.
const ACTIONS: [(&str, Shortcut, &str); 16] = [
    ("new_tab", Shortcut::NewTab, "Ctrl+T"),
    ("close_tab", Shortcut::CloseTab, "Ctrl+W"),
    ("reopen_tab", Shortcut::ReopenTab, "Ctrl+Shift+T"),
    ("private_window", Shortcut::PrivateWindow, "Ctrl+N"),
    ("overview", Shortcut::Overview, "Ctrl+Shift+A"),
    ("address", Shortcut::FocusAddress, "Ctrl+L"),
    ("bookmark", Shortcut::Bookmark, "Ctrl+D"),
    ("bookmarks", Shortcut::Bookmarks, "Ctrl+Shift+O"),
    ("history", Shortcut::History, "Ctrl+H"),
    ("downloads", Shortcut::Downloads, "Ctrl+J"),
    ("reader", Shortcut::Reader, ""),
    ("split", Shortcut::Split, ""),
    ("bare", Shortcut::Bare, "F11"),
    ("palette", Shortcut::Palette, ""),
    ("settings", Shortcut::Settings, ""),
    ("print", Shortcut::Print, "Ctrl+P"),
];

type Table = [Option<Key>; ACTIONS.len()];

thread_local! {
    /// One for all windows of the program, which share a thread.
    static TABLE: Cell<Table> = Cell::new(ours());
    /// The action that gets the next key pressed.
    static CATCHING: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Notices when Ctrl is pressed twice, quickly and alone.
#[derive(Clone, Copy, Debug, Default)]
pub struct Taps {
    /// Since when it is held, unless another key came to it.
    down: Option<Instant>,
    held: bool,
    last: Option<Instant>,
}

impl Taps {
    /// Returns whether this event ends the second tap.
    pub fn event(&mut self, ctrl: bool, down: bool, now: Instant) -> bool {
        let within = |since: Option<Instant>, limit| {
            since.is_some_and(|since| now.duration_since(since) < Duration::from_millis(limit))
        };
        match (ctrl, down) {
            (true, true) if !self.held => (self.held, self.down) = (true, Some(now)),
            (true, true) => {} // it repeats while held
            (true, false) => {
                let tapped = within(self.down, 300);
                let twice = tapped && within(self.last, 500);
                *self = Self { last: (tapped && !twice).then_some(now), ..Self::default() };
                return twice;
            }
            (false, true) => (self.down, self.last) = (None, None),
            (false, false) => {}
        }
        false
    }
}

/// A letter with Ctrl, or a function key. Everything else types or belongs to the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    ctrl: bool,
    shift: bool,
    /// As Windows counts them: letters by their code, F1 is 0x70.
    code: u8,
}

impl Key {
    /// `None` if it cannot be a shortcut.
    pub fn new(ctrl: bool, shift: bool, code: u32) -> Option<Self> {
        let code = u8::try_from(code).ok()?;
        let free = match code {
            // The page and the engine need these: copy, paste, cut, all, undo, redo, find, reload.
            b'A' | b'C' | b'F' | b'R' | b'X' | b'Y' => ctrl && shift,
            b'V' | b'Z' => false,
            b'A'..=b'Z' => ctrl,
            0x72 | 0x74 | 0x7b => false, // F3 finds, F5 reloads, F12 is for developers
            0x70..0x7c => true,
            _ => false,
        };
        free.then_some(Self { ctrl, shift, code })
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ctrl = if self.ctrl { "Ctrl+" } else { "" };
        let shift = if self.shift { "Shift+" } else { "" };
        match self.code {
            0x70.. => write!(f, "{ctrl}{shift}F{}", self.code - 0x6f),
            letter => write!(f, "{ctrl}{shift}{}", char::from(letter)),
        }
    }
}

impl FromStr for Key {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        let (ctrl, text) = text.strip_prefix("Ctrl+").map_or((false, text), |rest| (true, rest));
        let (shift, text) = text.strip_prefix("Shift+").map_or((false, text), |rest| (true, rest));
        let code = match text.as_bytes() {
            [letter @ b'A'..=b'Z'] => u32::from(*letter),
            [b'F', number @ ..] => {
                0x6f + str::from_utf8(number).ok().and_then(|n| n.parse::<u8>().ok()).ok_or(())? as u32
            }
            _ => return Err(()),
        };
        Self::new(ctrl, shift, code).ok_or(())
    }
}

fn ours() -> Table {
    ACTIONS.map(|(_, _, key)| key.parse().ok())
}

pub fn find(key: Key) -> Option<Shortcut> {
    let at = TABLE.get().iter().position(|other| *other == Some(key))?;
    Some(ACTIONS[at].1)
}

/// The key of an action as text, empty if it has none.
pub fn text(shortcut: Shortcut) -> String {
    let at = ACTIONS.iter().position(|(_, action, _)| *action == shortcut);
    at.and_then(|at| TABLE.get()[at]).map(|key| key.to_string()).unwrap_or_default()
}

/// Every action with its key, in the order of the settings.
pub fn all() -> Vec<(&'static str, String)> {
    ACTIONS.iter().map(|(name, action, _)| (*name, text(*action))).collect()
}

/// The next key pressed goes to the action of this name; `None` stops waiting.
pub fn catch(name: Option<&str>) {
    CATCHING.set(name.and_then(|name| ACTIONS.iter().position(|(other, ..)| *other == name)));
}

pub fn catching() -> Option<&'static str> {
    CATCHING.get().map(|at| ACTIONS[at].0)
}

/// Gives an action a key, or takes it away. An action that had the same key loses it; returns its name.
pub fn set(name: &str, key: Option<Key>) -> Option<&'static str> {
    let at = ACTIONS.iter().position(|(other, ..)| *other == name)?;
    let mut table = TABLE.get();
    let other = table.iter().position(|other| key.is_some() && *other == key).filter(|other| *other != at);
    if let Some(other) = other {
        table[other] = None;
    }
    table[at] = key;
    TABLE.set(table);
    other.map(|other| ACTIONS[other].0)
}

pub fn reset() {
    TABLE.set(ours());
}

/// A missing or damaged file means ours, like in `settings.rs`.
pub fn load(path: &Path) {
    reset();
    let file = fs::read(path).ok();
    let chosen: BTreeMap<String, Option<String>> =
        file.and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default();
    for (name, key) in chosen {
        match key.map(|key| key.parse()) {
            None => _ = set(&name, None),
            Some(Ok(key)) => _ = set(&name, Some(key)),
            Some(Err(())) => {}
        }
    }
}

pub fn save(path: &Path) -> io::Result<()> {
    let chosen: BTreeMap<_, _> = ACTIONS
        .iter()
        .zip(TABLE.get())
        .zip(ours())
        .filter(|((_, key), ours)| key != ours)
        .map(|(((name, ..), key), _)| (*name, key.map(|key| key.to_string())))
        .collect();
    let temporary = path.with_extension("tmp");
    fs::write(&temporary, serde_json::to_vec_pretty(&chosen)?)?;
    fs::rename(temporary, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_read_and_written_the_same() {
        assert!(ours().iter().flatten().all(|key| key.to_string().parse() == Ok(*key)));
        assert_eq!(ours().iter().flatten().count(), 12);
        for key in ["F1", "Shift+F2", "Ctrl+Shift+F11", "Ctrl+Shift+C", "Ctrl+B"] {
            assert_eq!(key.parse::<Key>().map(|key| key.to_string()).as_deref(), Ok(key));
        }
        for key in ["", "T", "Shift+T", "Ctrl+C", "Ctrl+V", "Ctrl+1", "F5", "F0", "F13", "F999", "Ctrl+Á"] {
            assert_eq!(key.parse::<Key>(), Err(()), "{key}");
        }
    }

    #[test]
    fn only_two_quick_taps_of_ctrl_alone_count() {
        let start = Instant::now();
        // Whether it is Ctrl, whether it goes down, and when.
        let play = |events: &[(bool, bool, u64)]| {
            let mut taps = Taps::default();
            let each = events
                .iter()
                .map(|(ctrl, down, at)| taps.event(*ctrl, *down, start + Duration::from_millis(*at)));
            each.filter(|twice| *twice).count()
        };
        let (d, u) = ((true, true), (true, false));
        let at = |(ctrl, down), time| (ctrl, down, time);
        assert_eq!(play(&[at(d, 0), at(u, 80), at(d, 200), at(u, 280)]), 1);
        assert_eq!(play(&[at(d, 0), at(u, 80), at(d, 200), at(u, 280), at(d, 400), at(u, 480)]), 1);
        assert_eq!(play(&[at(d, 0), at(u, 80), at(d, 900), at(u, 980)]), 0, "too far apart");
        assert_eq!(play(&[at(d, 0), at(d, 250), at(u, 400), at(d, 450), at(u, 500)]), 0, "held");
        let c = (false, true, 40);
        assert_eq!(play(&[at(d, 0), c, at(u, 80), at(d, 200), at(u, 280)]), 0, "copied");
    }

    #[test]
    fn a_key_belongs_to_one_action_and_the_choice_is_kept() {
        let file = std::env::temp_dir().join(format!("moray-keys-{}.json", std::process::id()));
        load(&file);
        let key: Key = "Ctrl+T".parse().unwrap();
        assert_eq!(set("history", Some(key)), Some("new_tab"));
        assert_eq!(set("history", Some(key)), None);
        assert_eq!((find(key), text(Shortcut::NewTab)), (Some(Shortcut::History), String::new()));
        save(&file).unwrap();
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&fs::read(&file).unwrap()).unwrap(),
            serde_json::json!({ "history": "Ctrl+T", "new_tab": null })
        );
        reset();
        assert_eq!(find(key), Some(Shortcut::NewTab));
        load(&file);
        assert_eq!((find(key), text(Shortcut::NewTab)), (Some(Shortcut::History), String::new()));
        fs::write(&file, r#"{"history":"Ctrl+C","nonsense":"F1","settings":"F1"}"#).unwrap();
        load(&file);
        assert_eq!((text(Shortcut::History), text(Shortcut::Settings)), ("Ctrl+H".into(), "F1".into()));
        fs::write(&file, "damaged").unwrap();
        load(&file);
        assert_eq!(TABLE.get(), ours());
        fs::remove_file(file).unwrap();
    }
}
