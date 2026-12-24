//! Tab order and selection. Knows nothing about windows or webviews.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TabId(u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rest {
    Awake,
    /// Suspended: scripts stop and Windows may reclaim the memory. Nothing is lost.
    Asleep,
    /// The page is gone and only its address is kept; it loads again when shown.
    Released,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    Sleep,
    Release,
}

/// How long a tab stays in the background before each step.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub sleep: Duration,
    pub release: Duration,
}

#[derive(Debug)]
pub struct Tab {
    pub id: TabId,
    pub title: String,
    pub loading: bool,
    /// A page element, such as a video, asked for the whole screen.
    pub fullscreen: bool,
    pub rest: Rest,
    /// When the tab went to the background; `None` while it is shown.
    pub hidden_since: Option<Instant>,
    /// Holds typed text that a reload would lose.
    pub typed: bool,
    /// Where to go when a released tab is shown again.
    pub url: String,
    /// The site's icon as a `data:` address.
    pub icon: Option<Rc<str>>,
    /// Kept small at the start of the strip.
    pub pinned: bool,
    pub playing: bool,
    pub muted: bool,
}

impl Tab {
    pub fn next_step(&self, now: Instant, limits: Limits) -> Step {
        let Some(since) = self.hidden_since else { return Step::Wait };
        let hidden = now.saturating_duration_since(since);
        match self.rest {
            Rest::Awake if hidden >= limits.sleep => Step::Sleep,
            // Only from sleep: a page that refuses to sleep, such as a call, is in use.
            Rest::Asleep if hidden >= limits.release && !self.typed => Step::Release,
            _ => Step::Wait,
        }
    }
}

/// Invariants: `active` names a tab in `list`, or `list` is empty; pinned tabs come first.
#[derive(Debug, Default)]
pub struct Tabs {
    list: Vec<Tab>,
    active: Option<TabId>,
    next_id: u32,
}

impl Tabs {
    /// Adds a tab right after the active one and selects it.
    pub fn open(&mut self) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        let at = self.active_index().map_or(self.list.len(), |i| i + 1).max(self.pinned());
        self.list.insert(
            at,
            Tab {
                id,
                title: String::new(),
                loading: false,
                fullscreen: false,
                rest: Rest::Awake,
                hidden_since: None,
                typed: false,
                url: String::new(),
                icon: None,
                pinned: false,
                playing: false,
                muted: false,
            },
        );
        self.active = Some(id);
        id
    }

    /// Closing the active tab selects its right neighbour, else the left one.
    pub fn close(&mut self, id: TabId) {
        let Some(index) = self.index(id) else { return };
        self.list.remove(index);
        if self.active == Some(id) {
            self.active = self.list.get(index).or(self.list.last()).map(|tab| tab.id);
        }
    }

    pub fn activate(&mut self, id: TabId) {
        if self.index(id).is_some() {
            self.active = Some(id);
        }
    }

    /// Moves a tab to `index`, or as near as the pinned tabs allow.
    pub fn move_to(&mut self, id: TabId, index: usize) {
        let Some(from) = self.index(id) else { return };
        let tab = self.list.remove(from);
        let pinned = self.pinned();
        let index = if tab.pinned { index.min(pinned) } else { index.clamp(pinned, self.list.len()) };
        self.list.insert(index, tab);
    }

    pub fn toggle_pin(&mut self, id: TabId) {
        let Some(tab) = self.get_mut(id) else { return };
        tab.pinned = !tab.pinned;
        // Next to the border between the two kinds.
        let index = if tab.pinned { usize::MAX } else { 0 };
        self.move_to(id, index);
    }

    fn pinned(&self) -> usize {
        self.list.iter().filter(|tab| tab.pinned).count()
    }

    pub fn cycle(&mut self, forward: bool) {
        let Some(index) = self.active_index() else { return };
        let count = self.list.len();
        let step = if forward { 1 } else { count - 1 };
        self.active = Some(self.list[(index + step) % count].id);
    }

    pub fn active(&self) -> Option<&Tab> {
        self.active_index().map(|i| &self.list[i])
    }

    pub fn get_mut(&mut self, id: TabId) -> Option<&mut Tab> {
        self.list.iter_mut().find(|tab| tab.id == id)
    }

    pub fn get(&self, id: TabId) -> Option<&Tab> {
        self.list.iter().find(|tab| tab.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Tab> {
        self.list.iter()
    }

    fn index(&self, id: TabId) -> Option<usize> {
        self.list.iter().position(|tab| tab.id == id)
    }

    fn active_index(&self) -> Option<usize> {
        self.active.and_then(|id| self.index(id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn three() -> (Tabs, [TabId; 3]) {
        let mut tabs = Tabs::default();
        let ids = [tabs.open(), tabs.open(), tabs.open()];
        (tabs, ids)
    }

    fn active(tabs: &Tabs) -> Option<TabId> {
        tabs.active().map(|tab| tab.id)
    }

    #[test]
    fn new_tab_opens_next_to_the_active_one() {
        let (mut tabs, [a, b, c]) = three();
        tabs.activate(a);
        let new = tabs.open();
        assert_eq!(tabs.iter().map(|t| t.id).collect::<Vec<_>>(), [a, new, b, c]);
        assert_eq!(active(&tabs), Some(new));
    }

    #[test]
    fn closing_the_active_tab_selects_a_neighbour() {
        let (mut tabs, [a, b, c]) = three();
        tabs.activate(b);
        tabs.close(b);
        assert_eq!(active(&tabs), Some(c));
        tabs.close(c);
        assert_eq!(active(&tabs), Some(a));
        tabs.close(a);
        assert_eq!(active(&tabs), None);
    }

    #[test]
    fn closing_a_background_tab_keeps_the_selection() {
        let (mut tabs, [a, _, c]) = three();
        tabs.close(a);
        assert_eq!(active(&tabs), Some(c));
    }

    #[test]
    fn cycling_wraps_both_ways() {
        let (mut tabs, [a, _, c]) = three();
        tabs.cycle(true);
        assert_eq!(active(&tabs), Some(a));
        tabs.cycle(false);
        assert_eq!(active(&tabs), Some(c));
    }

    #[test]
    fn pinned_tabs_stay_in_front() {
        let (mut tabs, [a, b, c]) = three();
        let order = |tabs: &Tabs| tabs.iter().map(|tab| tab.id).collect::<Vec<_>>();
        tabs.move_to(c, 0);
        assert_eq!(order(&tabs), [c, a, b]);
        tabs.toggle_pin(b);
        tabs.toggle_pin(a);
        assert_eq!(order(&tabs), [b, a, c]);
        tabs.move_to(c, 0);
        assert_eq!(order(&tabs), [b, a, c], "not before the pinned ones");
        tabs.move_to(b, 9);
        assert_eq!(order(&tabs), [a, b, c], "not after the others");
        tabs.activate(a);
        let new = tabs.open();
        assert_eq!(order(&tabs), [a, b, new, c]);
        tabs.toggle_pin(a);
        assert_eq!(order(&tabs), [b, a, new, c]);
    }

    #[test]
    fn events_for_closed_tabs_are_ignored() {
        let (mut tabs, [_, b, c]) = three();
        tabs.close(b);
        tabs.activate(b);
        tabs.close(b);
        assert!(tabs.get_mut(b).is_none());
        assert_eq!(active(&tabs), Some(c));
        assert_eq!(tabs.iter().count(), 2);
    }

    #[test]
    fn background_tabs_sleep_first_and_are_released_later() {
        let limits = Limits { sleep: Duration::from_secs(5), release: Duration::from_secs(30) };
        let (mut tabs, [a, ..]) = three();
        let tab = tabs.get_mut(a).unwrap();
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);

        assert_eq!(tab.next_step(after(99), limits), Step::Wait, "shown");
        tab.hidden_since = Some(start);
        assert_eq!(tab.next_step(after(4), limits), Step::Wait);
        assert_eq!(tab.next_step(after(5), limits), Step::Sleep);
        assert_eq!(tab.next_step(after(99), limits), Step::Sleep, "never released while awake");
        tab.rest = Rest::Asleep;
        assert_eq!(tab.next_step(after(29), limits), Step::Wait);
        assert_eq!(tab.next_step(after(30), limits), Step::Release);
        tab.typed = true;
        assert_eq!(tab.next_step(after(99), limits), Step::Wait, "typed text is kept");
        tab.rest = Rest::Released;
        assert_eq!(tab.next_step(after(99), limits), Step::Wait);
    }
}
