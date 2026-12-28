//! Tab order and selection. Knows nothing about windows or webviews.

use std::{
    rc::Rc,
    sync::atomic::{AtomicU32, Ordering},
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

/// A tab becomes lean after this part of the time it takes to fall asleep: 1 minute of 5.
const LEAN: u32 = 5;

#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Wait,
    /// Keep running with less memory.
    Lean,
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
    /// The engine was told to keep less in memory for it.
    pub lean: bool,
    /// Holds typed text that a reload would lose.
    pub typed: bool,
    /// How far down the page was when it fell asleep; a released tab returns there.
    pub scroll: f64,
    /// Where to go when a released tab is shown again.
    pub url: String,
    /// The site's icon as a `data:` address.
    pub icon: Option<Rc<str>>,
    /// The page was bookmarked before it was known whether that icon is its own or from the page before.
    pub icon_unsure: bool,
    /// Kept small at the start of the strip, whichever group is shown.
    pub pinned: bool,
    /// The name of its group, empty for the usual one. A group exists while it has a tab.
    pub group: String,
    pub playing: bool,
    pub muted: bool,
    /// The user paused or resumed it from our bar: whether it stands now.
    pub held: Option<bool>,
    pub media: Media,
    /// What the site calls its colour, or shows at its top; `None` if that is grey.
    pub colour: Option<[u8; 3]>,
    /// When its current page began.
    pub arrived: Option<Instant>,
}

/// What the page says about what it plays.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Media {
    pub title: String,
    pub next: bool,
    pub previous: bool,
}

impl Tab {
    pub fn new() -> Self {
        // A tab can move to another window, so the number has to be new in all of them.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let id = TabId(NEXT.fetch_add(1, Ordering::Relaxed));
        Self {
            id,
            title: String::new(),
            loading: false,
            fullscreen: false,
            rest: Rest::Awake,
            hidden_since: None,
            lean: false,
            typed: false,
            scroll: 0.0,
            url: String::new(),
            icon: None,
            icon_unsure: false,
            pinned: false,
            group: String::new(),
            playing: false,
            muted: false,
            held: None,
            media: Media::default(),
            colour: None,
            arrived: None,
        }
    }

    /// Whether our bar offers to control its sound.
    pub fn has_media(&self) -> bool {
        self.playing || self.held.is_some()
    }

    pub fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
        self.held = self.held.map(|_| !playing);
    }

    pub fn next_step(&self, now: Instant, limits: Limits) -> Step {
        let Some(since) = self.hidden_since else { return Step::Wait };
        let hidden = now.saturating_duration_since(since);
        match self.rest {
            Rest::Awake if hidden >= limits.sleep => Step::Sleep,
            Rest::Awake if hidden >= limits.sleep / LEAN && !self.lean => Step::Lean,
            // Only from sleep: a page that refuses to sleep, such as a call, is in use.
            Rest::Asleep if hidden >= limits.release && !self.typed => Step::Release,
            _ => Step::Wait,
        }
    }
}

/// Invariants: `active` names a tab in `list`, or `list` is empty; pinned tabs come first;
/// the active tab is pinned or in the shown group.
#[derive(Debug, Default)]
pub struct Tabs {
    list: Vec<Tab>,
    active: Option<TabId>,
    /// The strip shows only this one and the pinned tabs.
    group: String,
}

impl Tabs {
    /// Adds a tab right after the active one and selects it.
    pub fn open(&mut self) -> TabId {
        self.insert(Tab::new())
    }

    /// The same with a tab that exists already.
    pub fn insert(&mut self, mut tab: Tab) -> TabId {
        let id = tab.id;
        let at = self.active_index().map_or(self.list.len(), |i| i + 1).max(self.pinned());
        tab.group.clone_from(&self.group);
        self.list.insert(at, tab);
        self.active = Some(id);
        id
    }

    /// Closing the active tab selects its right neighbour, else the left one, else one of another group.
    pub fn close(&mut self, id: TabId) -> Option<Tab> {
        let index = self.index(id)?;
        if self.active == Some(id) {
            let mut shown = self.shown();
            let place = shown.iter().position(|tab| *tab == id).unwrap_or_default();
            shown.remove(place);
            let other = self.list.iter().rfind(|tab| tab.id != id).map(|tab| tab.id);
            self.active = shown.get(place).or(shown.last()).copied().or(other);
        }
        let tab = self.list.remove(index);
        self.settle();
        Some(tab)
    }

    /// Adds a tab of another window at the end and selects it. It joins the group shown here,
    /// but an empty window takes over the tab's own.
    pub fn take_in(&mut self, mut tab: Tab) {
        tab.pinned = false;
        if !self.list.is_empty() {
            tab.group.clone_from(&self.group);
        }
        self.active = Some(tab.id);
        self.list.push(tab);
        self.settle();
    }

    /// Also shows the group of that tab.
    pub fn activate(&mut self, id: TabId) {
        if self.index(id).is_some() {
            self.active = Some(id);
            self.settle();
        }
    }

    pub fn group(&self) -> &str {
        &self.group
    }

    /// The next tab opens in this group.
    pub fn enter_group(&mut self, name: &str) {
        name.clone_into(&mut self.group);
    }

    /// The names in use, the usual group's empty one first.
    pub fn groups(&self) -> Vec<&str> {
        let mut names = vec![""];
        for tab in self.list.iter().filter(|tab| !tab.pinned) {
            if !names.contains(&tab.group.as_str()) {
                names.push(&tab.group);
            }
        }
        names
    }

    pub fn set_group(&mut self, id: TabId, name: &str) {
        if let Some(tab) = self.get_mut(id) {
            name.clone_into(&mut tab.group);
            self.settle();
        }
    }

    /// Joins the two if `to` is in use; an empty `to` breaks the group up.
    pub fn rename_group(&mut self, from: &str, to: &str) {
        for name in self.list.iter_mut().map(|tab| &mut tab.group).chain([&mut self.group]) {
            if name == from {
                to.clone_into(name);
            }
        }
    }

    /// Shows the group of the active tab, or for a pinned one a group that has tabs.
    fn settle(&mut self) {
        let mut loose = self.list.iter().filter(|tab| !tab.pinned);
        let group = match self.active() {
            Some(tab) if !tab.pinned => Some(tab),
            _ if loose.clone().any(|tab| tab.group == self.group) => return,
            _ => loose.next(),
        };
        self.group = group.map(|tab| tab.group.clone()).unwrap_or_default();
    }

    /// What the strip shows, in its order.
    fn shown(&self) -> Vec<TabId> {
        self.list.iter().filter(|tab| tab.pinned || tab.group == self.group).map(|tab| tab.id).collect()
    }

    /// Selects a tab by its place, counted from 1; 9 is always the last one.
    pub fn activate_nth(&mut self, place: usize) {
        let shown = self.shown();
        if let Some(id) = if place == 9 { shown.last() } else { shown.get(place.saturating_sub(1)) } {
            self.activate(*id);
        }
    }

    /// The shown tabs besides `id` that may go together; pinned ones stay.
    pub fn others(&self, id: TabId, only_right: bool) -> Vec<TabId> {
        let from = if only_right { self.index(id).map_or(self.list.len(), |index| index + 1) } else { 0 };
        let others = self.list[from..].iter();
        others
            .filter(|tab| tab.id != id && !tab.pinned && tab.group == self.group)
            .map(|tab| tab.id)
            .collect()
    }

    /// Moves a tab to `index` in the strip, or as near as the pinned tabs allow.
    pub fn move_to(&mut self, id: TabId, index: usize) {
        let Some(from) = self.index(id) else { return };
        let tab = self.list.remove(from);
        let pinned = self.pinned();
        let shown = self.shown();
        let index = if tab.pinned { index.min(pinned) } else { index.clamp(pinned, shown.len()) };
        // Before the tab now at that place, else right after the last one shown.
        let after_last = || shown.last().and_then(|id| self.index(*id)).map_or(0, |last| last + 1);
        let at = if index == pinned {
            pinned
        } else {
            shown.get(index).and_then(|id| self.index(*id)).unwrap_or_else(after_last)
        };
        self.list.insert(at, tab);
    }

    /// Puts the shown tabs whose addresses are of the `same` site next to each other, in the order in
    /// which the sites come now. Pinned ones stay.
    pub fn gather(&mut self, same: impl Fn(&str, &str) -> bool) {
        let shown = |tab: &Tab| !tab.pinned && tab.group == self.group;
        let places: Vec<_> = (0..self.list.len()).filter(|at| shown(&self.list[*at])).collect();
        let mut left: Vec<TabId> = places.iter().map(|at| self.list[*at].id).collect();
        for place in places {
            // The next of the site before, else the first one left.
            let before = place.checked_sub(1).map(|at| &self.list[at]).filter(|tab| shown(tab));
            let next = before.and_then(|tab| {
                left.iter().position(|id| self.get(*id).is_some_and(|other| same(&tab.url, &other.url)))
            });
            let id = left.remove(next.unwrap_or_default());
            if let Some(from) = self.index(id) {
                self.list.swap(place, from);
            }
        }
    }

    pub fn toggle_pin(&mut self, id: TabId) {
        let group = self.group.clone();
        let Some(tab) = self.get_mut(id) else { return };
        tab.pinned = !tab.pinned;
        tab.group = group;
        // Next to the border between the two kinds.
        let index = if tab.pinned { usize::MAX } else { 0 };
        self.move_to(id, index);
        self.settle();
    }

    fn pinned(&self) -> usize {
        self.list.iter().filter(|tab| tab.pinned).count()
    }

    pub fn cycle(&mut self, forward: bool) {
        let shown = self.shown();
        let Some(index) = shown.iter().position(|id| Some(*id) == self.active) else { return };
        let step = if forward { 1 } else { shown.len() - 1 };
        self.active = Some(shown[(index + step) % shown.len()]);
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
    fn a_tab_moves_to_another_window() {
        let (mut tabs, [a, b, c]) = three();
        tabs.set_group(a, "Munka");
        tabs.toggle_pin(b);
        let (mut new, mut other) = (Tabs::default(), Tabs::default());
        new.take_in(tabs.close(a).unwrap());
        assert_eq!((active(&new), new.group()), (Some(a), "Munka"));
        let here = other.open();
        assert_ne!(here, a, "numbers are never shared");
        for (tabs, id) in [(&mut new, a), (&mut tabs, b)] {
            other.take_in(tabs.close(id).unwrap());
        }
        assert_eq!(other.shown(), [here, a, b]);
        assert_eq!((active(&other), other.get(b).unwrap().pinned), (Some(b), false));
        assert_eq!((active(&new), active(&tabs)), (None, Some(c)));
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
    fn tabs_of_a_site_come_together() {
        let mut tabs = Tabs::default();
        for url in ["b1", "a1", "b2", "x", "c1", "a2", "b3"] {
            let id = tabs.open();
            tabs.get_mut(id).unwrap().url = url.into();
        }
        let id_of = |tabs: &Tabs, url: &str| tabs.iter().find(|tab| tab.url == url).unwrap().id;
        let (pinned, other) = (id_of(&tabs, "b2"), id_of(&tabs, "x"));
        tabs.toggle_pin(pinned);
        tabs.set_group(other, "Work");
        tabs.gather(|one, other| one[..1] == other[..1]);
        let urls = |tabs: &Tabs| tabs.iter().map(|tab| tab.url.clone()).collect::<Vec<_>>().join(" ");
        // Of the shown ones; the one of another group has kept its place in the list.
        assert_eq!(urls(&tabs), "b2 b1 b3 x a1 a2 c1");
        assert_eq!(active(&tabs), Some(id_of(&tabs, "b3")));
        tabs.gather(|_, _| false);
        assert_eq!(urls(&tabs), "b2 b1 b3 x a1 a2 c1");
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
    fn only_the_shown_group_takes_part() {
        let (mut tabs, [a, b, c]) = three();
        let order = |tabs: &Tabs| tabs.iter().map(|tab| tab.id).collect::<Vec<_>>();
        tabs.set_group(b, "work");
        assert_eq!((tabs.group(), tabs.shown()), ("", vec![a, c]), "a background tab leaves");
        tabs.cycle(true);
        assert_eq!(active(&tabs), Some(a));
        assert_eq!(tabs.others(a, false), [c]);
        tabs.activate_nth(2);
        assert_eq!(active(&tabs), Some(c));
        tabs.move_to(c, 0);
        assert_eq!(order(&tabs), [c, a, b]);
        tabs.move_to(c, 1);
        assert_eq!(tabs.shown(), [a, c]);

        tabs.activate(b);
        assert_eq!((tabs.group(), tabs.shown()), ("work", vec![b]));
        let d = tabs.open();
        assert_eq!(tabs.shown(), [b, d], "a new tab joins the shown group");
        tabs.toggle_pin(b);
        tabs.activate(a);
        assert_eq!(tabs.shown(), [b, a, c], "a pinned tab is in every group");
        assert_eq!(tabs.groups(), ["", "work"]);

        tabs.rename_group("work", "play");
        tabs.activate(d);
        assert_eq!(tabs.group(), "play");
        tabs.close(d);
        assert_eq!((active(&tabs), tabs.group()), (Some(b), ""), "the group went with its last tab");
        tabs.toggle_pin(b);
        assert_eq!(tabs.shown(), [b, a, c]);
    }

    #[test]
    fn no_tab_is_lost_when_a_group_ends() {
        let (mut tabs, [a, b, c]) = three();
        tabs.set_group(c, "work");
        assert_eq!(tabs.shown(), [c], "the active tab takes the strip along");
        tabs.close(c);
        assert_eq!((active(&tabs), tabs.shown()), (Some(b), vec![a, b]));
        tabs.set_group(a, "work");
        tabs.rename_group("work", "");
        assert_eq!((tabs.groups(), tabs.shown()), (vec![""], vec![a, b]));
        tabs.enter_group("new");
        let d = tabs.open();
        assert_eq!((tabs.group(), tabs.shown()), ("new", vec![d]));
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
        assert_eq!(tab.next_step(after(0), limits), Step::Wait);
        assert_eq!(tab.next_step(after(1), limits), Step::Lean);
        tab.lean = true;
        assert_eq!(tab.next_step(after(4), limits), Step::Wait, "told once");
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

    #[test]
    fn places_and_groups() {
        let mut tabs = Tabs::default();
        let ids: Vec<_> = (0..11).map(|_| tabs.open()).collect();
        tabs.toggle_pin(ids[0]);
        for (place, tab) in [(1, 0), (8, 7), (9, 10)] {
            tabs.activate_nth(place);
            assert_eq!(tabs.active, Some(ids[tab]));
        }
        assert_eq!(tabs.others(ids[8], true), ids[9..]);
        assert_eq!(tabs.others(ids[8], false).len(), 9, "neither itself nor the pinned one");
        tabs.close(ids[10]);
        tabs.activate_nth(9);
        assert_eq!(tabs.active, Some(ids[9]));
        for id in &ids[3..] {
            tabs.close(*id);
        }
        tabs.activate_nth(5);
        assert_eq!(tabs.active, Some(ids[2]), "no such place, nothing changes");
    }
}
