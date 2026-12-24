//! Tab order and selection. Knows nothing about windows or webviews.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TabId(u32);

#[derive(Debug)]
pub struct Tab {
    pub id: TabId,
    pub title: String,
    pub loading: bool,
    /// A page element, such as a video, asked for the whole screen.
    pub fullscreen: bool,
}

/// Invariant: `active` names a tab in `list`, or `list` is empty.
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
        let at = self.active_index().map_or(self.list.len(), |i| i + 1);
        self.list.insert(at, Tab { id, title: String::new(), loading: false, fullscreen: false });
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
    fn events_for_closed_tabs_are_ignored() {
        let (mut tabs, [_, b, c]) = three();
        tabs.close(b);
        tabs.activate(b);
        tabs.close(b);
        assert!(tabs.get_mut(b).is_none());
        assert_eq!(active(&tabs), Some(c));
        assert_eq!(tabs.iter().count(), 2);
    }
}
