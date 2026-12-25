//! History, bookmarks and the open tabs, in one SQLite file.

use std::{path::Path, rc::Rc};

use rusqlite::{Connection, OptionalExtension, Result, Row, params, params_from_iter};
use serde::Serialize;

use crate::report::Counts;

/// `text` is the lower-case title and address, because SQLite only folds ASCII.
const SCHEMA: &str = "
    PRAGMA journal_mode = WAL;
    PRAGMA synchronous = NORMAL;
    PRAGMA secure_delete = ON;
    CREATE TABLE IF NOT EXISTS page (
        url TEXT PRIMARY KEY,
        title TEXT NOT NULL DEFAULT '',
        text TEXT NOT NULL,
        visits INTEGER NOT NULL DEFAULT 0,
        last REAL NOT NULL DEFAULT 0,
        bookmark INTEGER NOT NULL DEFAULT 0
    ) WITHOUT ROWID;
    CREATE TABLE IF NOT EXISTS session (
        position INTEGER PRIMARY KEY,
        url TEXT NOT NULL,
        active INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS blocked (
        day INTEGER NOT NULL,
        site TEXT NOT NULL,
        count INTEGER NOT NULL,
        PRIMARY KEY (day, site)
    ) WITHOUT ROWID;";

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Page {
    pub url: String,
    pub title: String,
    pub bookmark: bool,
}

/// A bookmark on the start page.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Favourite {
    pub url: String,
    pub title: String,
    pub icon: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedTab {
    pub url: String,
    /// Comes from the history; not saved again.
    pub title: String,
    pub active: bool,
    pub pinned: bool,
    pub group: String,
    pub icon: Option<Rc<str>>,
}

pub struct Store(Connection);

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::prepare(Connection::open(path)?)
    }

    /// Forgets everything on exit.
    pub fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(db: Connection) -> Result<Self> {
        db.execute_batch(SCHEMA)?;
        // Added after the first version; older files get them here.
        // `later` is when the page went on the reading list; NULL if it is not there.
        let columns = [
            ("session", "pinned INTEGER NOT NULL DEFAULT 0"),
            ("session", "icon TEXT"),
            ("session", "tab_group TEXT NOT NULL DEFAULT ''"),
            ("page", "later REAL"),
            ("page", "icon TEXT"),
        ];
        for (table, column) in columns {
            let name = column.split(' ').next();
            if !db
                .prepare("SELECT 1 FROM pragma_table_info(?1) WHERE name = ?2")?
                .exists(params![table, name])?
            {
                db.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column}"))?;
            }
        }
        db.execute_batch(
            "DELETE FROM page WHERE NOT bookmark AND later IS NULL AND last < julianday('now') - 90;
             DELETE FROM blocked WHERE day <= julianday('now') - 30",
        )?;
        Ok(Self(db))
    }

    /// Takes the page off the reading list. The title usually arrives later, through [`Store::set_title`].
    pub fn visit(&self, url: &str) -> Result<()> {
        if !is_web(url) {
            return Ok(());
        }
        self.0.execute(
            "INSERT INTO page (url, text, visits, last) VALUES (?1, ?2, 1, julianday('now'))
             ON CONFLICT (url) DO UPDATE SET visits = visits + 1, last = excluded.last, later = NULL",
            [url, &searchable("", url)],
        )?;
        Ok(())
    }

    pub fn set_title(&self, url: &str, title: &str) -> Result<()> {
        let text = searchable(title, url);
        self.0.execute("UPDATE page SET title = ?2, text = ?3 WHERE url = ?1", [url, title, &text])?;
        Ok(())
    }

    pub fn toggle_bookmark(&self, url: &str, title: &str) -> Result<()> {
        self.0.execute(
            "INSERT INTO page (url, title, text, bookmark) VALUES (?1, ?2, ?3, 1)
             ON CONFLICT (url) DO UPDATE SET bookmark = NOT bookmark",
            [url, title, &searchable(title, url)],
        )?;
        Ok(())
    }

    /// Only bookmarks have an icon.
    pub fn set_icon(&self, url: &str, icon: Option<&str>) -> Result<()> {
        self.0.execute("UPDATE page SET icon = ?2 WHERE url = ?1 AND bookmark", params![url, icon])?;
        Ok(())
    }

    /// The bookmarks used most.
    pub fn favourites(&self, limit: usize) -> Result<Vec<Favourite>> {
        let mut statement = self.0.prepare(
            "SELECT url, title, icon FROM page WHERE bookmark ORDER BY visits DESC, title, url LIMIT ?1",
        )?;
        let pages = statement.query_map([limit as i64], |row| {
            Ok(Favourite { url: row.get(0)?, title: row.get(1)?, icon: row.get(2)? })
        })?;
        pages.collect()
    }

    /// Adds (address, title) pairs and returns how many were not bookmarks before.
    pub fn add_bookmarks(&self, pages: &[(String, String)]) -> Result<usize> {
        let change = self.0.unchecked_transaction()?;
        let mut added = 0;
        for (url, title) in pages {
            added += change.execute(
                "INSERT INTO page (url, title, text, bookmark) VALUES (?1, ?2, ?3, 1)
                 ON CONFLICT (url) DO UPDATE SET bookmark = 1 WHERE NOT bookmark",
                [url, title, &searchable(title, url)],
            )?;
        }
        change.commit()?;
        Ok(added)
    }

    pub fn is_bookmarked(&self, url: &str) -> Result<bool> {
        let found = self.0.query_row("SELECT bookmark FROM page WHERE url = ?1", [url], |row| row.get(0));
        Ok(found.optional()?.unwrap_or(false))
    }

    /// Pages that contain every word of `query`: bookmarks first, then the most
    /// visited ones. Without a query: bookmarks in use, the latest pages, and last
    /// the bookmarks never opened here, so that an import does not bury the rest.
    pub fn find(&self, query: &str) -> Result<Vec<Page>> {
        let query = query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let order =
            if words.is_empty() { "(bookmark AND visits > 0) DESC" } else { "bookmark DESC, visits DESC" };
        let sql = format!(
            "SELECT url, title, bookmark FROM page WHERE (bookmark OR visits > 0) {}
             ORDER BY {order}, last DESC, title LIMIT 200",
            "AND instr(text, ?) ".repeat(words.len()),
        );
        let mut statement = self.0.prepare(&sql)?;
        statement.query_map(params_from_iter(words), read_page)?.collect()
    }

    /// Puts a page on the reading list.
    pub fn save_later(&self, url: &str, title: &str) -> Result<()> {
        self.0.execute(
            "INSERT INTO page (url, title, text, later) VALUES (?1, ?2, ?3, julianday('now'))
             ON CONFLICT (url) DO UPDATE SET later = excluded.later",
            [url, title, &searchable(title, url)],
        )?;
        Ok(())
    }

    pub fn remove_later(&self, url: &str) -> Result<()> {
        self.0.execute("UPDATE page SET later = NULL WHERE url = ?1", [url])?;
        Ok(())
    }

    /// The reading list, the latest first.
    pub fn later(&self) -> Result<Vec<Page>> {
        let mut statement = self.0.prepare(
            "SELECT url, title, bookmark FROM page WHERE later IS NOT NULL ORDER BY later DESC, url",
        )?;
        statement.query_map([], read_page)?.collect()
    }

    /// Removes a page from both history and bookmarks.
    pub fn forget(&self, url: &str) -> Result<()> {
        self.0.execute("UPDATE page SET bookmark = 0, visits = 0, last = 0 WHERE url = ?1", [url])?;
        self.0.execute("DELETE FROM page WHERE url = ?1 AND later IS NULL", [url])?;
        Ok(())
    }

    /// Adds to what the shield stopped today.
    pub fn add_blocked(&self, counts: &Counts) -> Result<()> {
        let change = self.0.unchecked_transaction()?;
        for (site, count) in counts {
            change.execute(
                "INSERT INTO blocked VALUES (cast(julianday('now') AS INTEGER), ?1, ?2)
                 ON CONFLICT DO UPDATE SET count = count + excluded.count",
                params![site, *count as i64],
            )?;
        }
        change.commit()
    }

    /// What the shield stopped in the last 30 days.
    pub fn blocked(&self) -> Result<Counts> {
        let mut statement = self.0.prepare("SELECT site, sum(count) FROM blocked GROUP BY site")?;
        statement.query_map([], |row| Ok((row.get(0)?, row.get::<_, i64>(1)? as u64)))?.collect()
    }

    /// Bookmarks and the reading list stay.
    pub fn clear_history(&self) -> Result<()> {
        self.0.execute_batch(
            "DELETE FROM page WHERE NOT bookmark AND later IS NULL; UPDATE page SET visits = 0, last = 0;
             DELETE FROM blocked;",
        )
    }

    pub fn session(&self) -> Result<Vec<SavedTab>> {
        let mut statement = self.0.prepare(
            "SELECT url, coalesce(title, ''), active, pinned, session.icon, tab_group FROM session LEFT JOIN page USING (url) ORDER BY position",
        )?;
        let tabs = statement.query_map([], |row| {
            Ok(SavedTab {
                url: row.get(0)?,
                title: row.get(1)?,
                active: row.get(2)?,
                pinned: row.get(3)?,
                icon: row.get(4)?,
                group: row.get(5)?,
            })
        })?;
        tabs.collect()
    }

    /// Replaces the saved tabs.
    pub fn save_session(&self, tabs: &[SavedTab]) -> Result<()> {
        let change = self.0.unchecked_transaction()?;
        change.execute("DELETE FROM session", [])?;
        for tab in tabs {
            change.execute(
                "INSERT INTO session (url, active, pinned, icon, tab_group) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![tab.url, tab.active, tab.pinned, tab.icon, tab.group],
            )?;
        }
        change.commit()
    }
}

fn read_page(row: &Row) -> Result<Page> {
    Ok(Page { url: row.get(0)?, title: row.get(1)?, bookmark: row.get(2)? })
}

pub fn is_web(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

fn searchable(title: &str, url: &str) -> String {
    format!("{title} {url}").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn urls(store: &Store, query: &str) -> Vec<String> {
        store.find(query).unwrap().into_iter().map(|page| page.url).collect()
    }

    #[test]
    fn finds_every_word_in_any_order_and_case() {
        let store = Store::in_memory().unwrap();
        store.visit("https://a.hu/x").unwrap();
        store.set_title("https://a.hu/x", "ÁRVÍZTŰRŐ Tükörfúró 100%").unwrap();
        store.visit("https://b.hu/").unwrap();
        store.visit("about:blank").unwrap();

        assert_eq!(urls(&store, "tükör árvíz"), ["https://a.hu/x"]);
        assert_eq!(urls(&store, "A.HU 100%"), ["https://a.hu/x"]);
        assert_eq!(urls(&store, "%"), ["https://a.hu/x"], "no wildcards");
        assert_eq!(urls(&store, "árvíz b.hu"), [""; 0]);
        assert_eq!(urls(&store, " ").len(), 2, "about:blank is not history");
    }

    #[test]
    fn bookmarks_lead_and_survive_clearing_the_history() {
        let store = Store::in_memory().unwrap();
        for url in ["https://rare.hu/", "https://often.hu/", "https://often.hu/", "https://saved.hu/"] {
            store.visit(url).unwrap();
        }
        store.toggle_bookmark("https://saved.hu/", "Saved").unwrap();
        store.set_title("https://saved.hu/", "Saved").unwrap();
        for url in ["https://saved.hu/", "https://often.hu/"] {
            store.set_icon(url, Some("data:,x")).unwrap();
        }
        let saved = Favourite {
            url: "https://saved.hu/".into(),
            title: "Saved".into(),
            icon: Some("data:,x".into()),
        };
        assert_eq!(store.favourites(9).unwrap(), [saved]);
        assert_eq!(urls(&store, "hu"), ["https://saved.hu/", "https://often.hu/", "https://rare.hu/"]);

        store.clear_history().unwrap();
        assert_eq!(urls(&store, ""), ["https://saved.hu/"]);
        assert!(store.is_bookmarked("https://saved.hu/").unwrap());

        store.toggle_bookmark("https://saved.hu/", "Saved").unwrap();
        assert_eq!(urls(&store, ""), [""; 0]);
    }

    #[test]
    fn the_reading_list_keeps_a_page_until_it_is_opened() {
        let list = |store: &Store| -> Vec<_> { store.later().unwrap().into_iter().map(|p| p.url).collect() };
        let store = Store::in_memory().unwrap();
        store.visit("https://read.hu/").unwrap();
        store.save_later("https://read.hu/", "Read").unwrap();
        store.save_later("https://new.hu/", "New").unwrap();
        assert_eq!(urls(&store, ""), ["https://read.hu/"], "an unread page is not history");

        store.forget("https://read.hu/").unwrap();
        store.clear_history().unwrap();
        assert_eq!(urls(&store, ""), [""; 0]);
        let store = Store::prepare(store.0).unwrap(); // the next start drops old pages
        assert_eq!(list(&store).len(), 2);

        store.visit("https://read.hu/").unwrap();
        assert_eq!(list(&store), ["https://new.hu/"]);
        store.remove_later("https://new.hu/").unwrap();
        assert_eq!(list(&store), [""; 0]);
    }

    #[test]
    fn what_the_shield_stopped_adds_up_for_30_days() {
        let store = Store::in_memory().unwrap();
        let counts =
            |list: &[(&str, u64)]| -> Counts { list.iter().map(|(s, n)| ((*s).into(), *n)).collect() };
        store.add_blocked(&counts(&[("a.hu", 2), ("b.hu", 1)])).unwrap();
        store.add_blocked(&counts(&[("a.hu", 3)])).unwrap();
        store.0.execute("INSERT INTO blocked SELECT day - 40, 'old.hu', 9 FROM blocked LIMIT 1", []).unwrap();
        let store = Store::prepare(store.0).unwrap();
        assert_eq!(store.blocked().unwrap(), counts(&[("a.hu", 5), ("b.hu", 1)]));
        store.clear_history().unwrap();
        assert!(store.blocked().unwrap().is_empty());
    }

    #[test]
    fn imported_bookmarks_are_added_once_and_do_not_bury_the_history() {
        let store = Store::in_memory().unwrap();
        store.visit("https://seen.hu/").unwrap();
        store.visit("https://both.hu/").unwrap();
        let pages =
            ["https://new.hu/", "https://both.hu/", "https://new.hu/"].map(|url| (url.into(), "T".into()));
        assert_eq!(store.add_bookmarks(&pages).unwrap(), 2);
        assert_eq!(store.add_bookmarks(&pages).unwrap(), 0);
        assert_eq!(urls(&store, ""), ["https://both.hu/", "https://seen.hu/", "https://new.hu/"]);
        assert_eq!(urls(&store, "t new"), ["https://new.hu/"]);
    }

    #[test]
    fn tabs_saved_by_the_first_version_are_kept() {
        let old = Connection::open_in_memory().unwrap();
        old.execute_batch(
            "CREATE TABLE session (position INTEGER PRIMARY KEY, url TEXT NOT NULL, active INTEGER NOT NULL);
             INSERT INTO session (url, active) VALUES ('https://a.hu/', 1);",
        )
        .unwrap();
        let expected = SavedTab { url: "https://a.hu/".into(), active: true, ..SavedTab::default() };
        assert_eq!(Store::prepare(old).unwrap().session().unwrap(), [expected]);
    }

    #[test]
    fn session_keeps_order_titles_and_the_active_tab() {
        let store = Store::in_memory().unwrap();
        store.visit("https://a.hu/").unwrap();
        store.set_title("https://a.hu/", "A").unwrap();
        let tab = |url: &str, title: &str, active| SavedTab {
            url: url.into(),
            title: title.into(),
            active,
            pinned: active,
            group: if active { "Suli".into() } else { String::new() },
            icon: active.then(|| "data:,x".into()),
        };

        store.save_session(&[tab("https://z.hu/", "", false)]).unwrap();
        store
            .save_session(&[
                tab("https://b.hu/", "", false),
                tab("https://a.hu/", "", true),
                tab("https://b.hu/", "", false),
            ])
            .unwrap();
        assert_eq!(
            store.session().unwrap(),
            [
                tab("https://b.hu/", "", false),
                tab("https://a.hu/", "A", true),
                tab("https://b.hu/", "", false)
            ]
        );
    }
}
