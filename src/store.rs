//! History, bookmarks and the open tabs, in one SQLite file.

use std::{collections::BTreeMap, path::Path, rc::Rc};

use rusqlite::{Connection, OptionalExtension, Result, Row, params, params_from_iter};
use serde::{Deserialize, Serialize};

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
    CREATE TABLE IF NOT EXISTS session_window (
        number INTEGER PRIMARY KEY,
        x INTEGER NOT NULL,
        y INTEGER NOT NULL,
        width INTEGER NOT NULL,
        height INTEGER NOT NULL,
        maximised INTEGER NOT NULL
    );
    CREATE TABLE IF NOT EXISTS blocked (
        day INTEGER NOT NULL,
        site TEXT NOT NULL,
        count INTEGER NOT NULL,
        PRIMARY KEY (day, site)
    ) WITHOUT ROWID;
    CREATE TABLE IF NOT EXISTS folder (
        id INTEGER PRIMARY KEY,
        parent INTEGER NOT NULL,
        name TEXT NOT NULL
    );
    CREATE TABLE IF NOT EXISTS mark (
        id INTEGER PRIMARY KEY,
        url TEXT NOT NULL,
        title TEXT NOT NULL,
        quote TEXT NOT NULL,
        exact TEXT NOT NULL,
        before TEXT NOT NULL,
        after TEXT NOT NULL,
        note TEXT NOT NULL DEFAULT ''
    );
    CREATE INDEX IF NOT EXISTS mark_url ON mark (url);
    CREATE TABLE IF NOT EXISTS watch (
        id INTEGER PRIMARY KEY,
        url TEXT NOT NULL,
        title TEXT NOT NULL,
        part TEXT NOT NULL,
        text TEXT,
        old TEXT,
        due INTEGER NOT NULL DEFAULT 0,
        lost INTEGER NOT NULL DEFAULT 0,
        UNIQUE (url, part)
    );";

/// The folders inside of the folder `?1`, and itself. A folder of the bookmarks has a number from 1;
/// 0 stands for the bookmarks outside of any.
const INSIDE: &str = "WITH RECURSIVE inside (id) AS
    (SELECT ?1 UNION SELECT folder.id FROM folder JOIN inside ON folder.parent = inside.id)";
/// What a page loses when it is no bookmark any more.
const NO_BOOKMARK: &str = "bookmark = 0, name = NULL, folder = 0, place = 0";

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

/// One line of the history. A page is listed once, on the day it was last seen.
// ponytail: only the last visit is stored; a table of visits if someone misses the earlier ones
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Visit {
    pub url: String,
    pub title: String,
    /// Year, month and day, here and not in Greenwich.
    pub day: String,
    pub time: String,
}

/// A highlighted passage as `marks.js` finds it again: without white space, and with what stands around it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Passage {
    /// As the user saw it.
    #[serde(skip_serializing)]
    pub quote: String,
    pub exact: String,
    pub before: String,
    pub after: String,
}

/// The same for the list.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Mark {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub quote: String,
    pub note: String,
}

/// A page, or a part of it, that is looked at every day.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Watch {
    pub id: i64,
    pub url: String,
    pub title: String,
    /// Of only a part. A whole page is too long to show.
    pub is_part: bool,
    /// The beginning of what it says; nothing before the first look.
    pub text: Option<String>,
    /// What it said before, until the user has seen that it changed.
    pub old: Option<String>,
    /// It was not there the last time.
    pub lost: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Folder {
    pub id: i64,
    pub parent: i64,
    pub name: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Bookmark {
    pub url: String,
    pub title: String,
    pub icon: Option<String>,
    pub folder: i64,
}

/// A bookmark of another browser, with the names of the folders around it, the outermost first.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Imported {
    pub url: String,
    pub title: String,
    pub folders: Vec<String>,
}

/// What a backup holds of all this.
#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    bookmarks: Vec<Imported>,
    /// Of the bookmarks: address and icon.
    icons: Vec<(String, String)>,
    /// The reading list: address, title and when it was put there.
    later: Vec<(String, String, f64)>,
    /// Highlights: address, title, quote, exact, before, after and note.
    marks: Vec<[String; 7]>,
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

/// Where a window is on the screen, in pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    /// Without the frame that Windows adds. Of a maximised window: what it goes back to.
    pub width: u32,
    pub height: u32,
    pub maximised: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedWindow {
    /// Unknown if version 0.2.0 or older saved it.
    pub place: Option<Place>,
    pub tabs: Vec<SavedTab>,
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
            // Its number in `session_window`. An older version leaves this at 0, so its tabs share a window.
            ("session", "in_window INTEGER NOT NULL DEFAULT 0"),
            ("page", "later REAL"),
            ("page", "icon TEXT"),
            // Of a bookmark: what the user calls it, unlike `title`, and where it stands.
            // Not `position`: version 0.2.0 would then no longer know which table it means.
            ("page", "name TEXT"),
            ("page", "folder INTEGER NOT NULL DEFAULT 0"),
            ("page", "place INTEGER NOT NULL DEFAULT 0"),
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
        self.0.execute("UPDATE page SET title = ?2 WHERE url = ?1", [url, title])?;
        self.index(url)
    }

    /// Makes a page findable by its title, its address and the name that the user gave it.
    fn index(&self, url: &str) -> Result<()> {
        let names = "SELECT coalesce(name || ' ', '') || title FROM page WHERE url = ?1";
        if let Some(names) = self.0.query_row(names, [url], |row| row.get::<_, String>(0)).optional()? {
            self.0.execute("UPDATE page SET text = ?2 WHERE url = ?1", [url, &searchable(&names, url)])?;
        }
        Ok(())
    }

    /// A new one stands last, outside of any folder.
    pub fn toggle_bookmark(&self, url: &str, title: &str) -> Result<()> {
        if self.is_bookmarked(url)? {
            return self.remove_bookmark(url);
        }
        self.0.execute(
            "INSERT INTO page (url, title, text, bookmark, place) VALUES (?1, ?2, ?3, 1, ?4)
             ON CONFLICT (url) DO UPDATE SET bookmark = 1, place = excluded.place,
                 title = coalesce(nullif(excluded.title, ''), title)", // a page that changed its address has none yet
            params![url, title, searchable(title, url), self.next_position()?],
        )?;
        self.index(url)
    }

    /// After every bookmark, in whichever folder.
    fn next_position(&self) -> Result<i64> {
        self.0.query_row("SELECT coalesce(max(place), 0) + 1 FROM page", [], |row| row.get(0))
    }

    pub fn remove_bookmark(&self, url: &str) -> Result<()> {
        self.0.execute(&format!("UPDATE page SET {NO_BOOKMARK} WHERE url = ?1"), [url])?;
        self.index(url)
    }

    /// Folders by name, bookmarks in their order.
    pub fn bookmarks(&self) -> Result<(Vec<Folder>, Vec<Bookmark>)> {
        let mut folders = self.0.prepare("SELECT id, parent, name FROM folder ORDER BY name, id")?;
        let folders = folders
            .query_map([], |row| Ok(Folder { id: row.get(0)?, parent: row.get(1)?, name: row.get(2)? }))?;
        let mut pages = self.0.prepare(
            "SELECT url, coalesce(name, title), icon, folder FROM page WHERE bookmark
             ORDER BY place, title, url",
        )?;
        let pages = pages.query_map([], |row| {
            Ok(Bookmark { url: row.get(0)?, title: row.get(1)?, icon: row.get(2)?, folder: row.get(3)? })
        })?;
        Ok((folders.collect::<Result<_>>()?, pages.collect::<Result<_>>()?))
    }

    /// An empty name gives the bookmark the title of its page again.
    pub fn name_bookmark(&self, url: &str, name: &str) -> Result<()> {
        let name = Some(name.trim()).filter(|name| !name.is_empty());
        self.0.execute("UPDATE page SET name = ?2 WHERE url = ?1 AND bookmark", params![url, name])?;
        self.index(url)
    }

    /// Puts a bookmark into a folder, before the one that is at `index` there, not counting itself.
    pub fn place_bookmark(&self, url: &str, folder: i64, index: usize) -> Result<()> {
        if !self.is_bookmarked(url)? || !self.has_folder(folder)? {
            return Ok(());
        }
        let change = self.0.unchecked_transaction()?;
        let mut order: Vec<String> = change
            .prepare(
                "SELECT url FROM page WHERE bookmark AND folder = ?1 AND url <> ?2 ORDER BY place, title, url",
            )?
            .query_map(params![folder, url], |row| row.get(0))?
            .collect::<Result<_>>()?;
        order.insert(index.min(order.len()), url.into());
        for (position, url) in order.iter().enumerate() {
            change.execute(
                "UPDATE page SET folder = ?2, place = ?3 WHERE url = ?1",
                params![url, folder, position as i64],
            )?;
        }
        change.commit()
    }

    fn has_folder(&self, id: i64) -> Result<bool> {
        Ok(id == 0 || self.0.prepare("SELECT 1 FROM folder WHERE id = ?1")?.exists([id])?)
    }

    pub fn add_folder(&self, name: &str, parent: i64) -> Result<()> {
        if !name.trim().is_empty() && self.has_folder(parent)? {
            self.0
                .execute("INSERT INTO folder (parent, name) VALUES (?1, ?2)", params![parent, name.trim()])?;
        }
        Ok(())
    }

    /// A folder never gets into itself.
    pub fn change_folder(&self, id: i64, name: &str, parent: i64) -> Result<()> {
        if !name.trim().is_empty() && self.has_folder(parent)? {
            self.0.execute(
                &format!(
                    "{INSIDE} UPDATE folder SET name = ?2, parent = iif(?3 IN inside, parent, ?3) WHERE id = ?1"
                ),
                params![id, name.trim(), parent],
            )?;
        }
        Ok(())
    }

    /// How many bookmarks are in a folder and those inside of it.
    pub fn count_in_folder(&self, id: i64) -> Result<usize> {
        let count = format!("{INSIDE} SELECT count(*) FROM page WHERE bookmark AND folder IN inside");
        Ok(self.0.query_row(&count, [id], |row| row.get::<_, i64>(0))? as usize)
    }

    /// With all that is in it.
    pub fn remove_folder(&self, id: i64) -> Result<()> {
        if id == 0 {
            return Ok(());
        }
        let change = self.0.unchecked_transaction()?;
        change.execute(
            &format!("{INSIDE} UPDATE page SET {NO_BOOKMARK} WHERE bookmark AND folder IN inside"),
            [id],
        )?;
        change.execute(&format!("{INSIDE} DELETE FROM folder WHERE id IN inside"), [id])?;
        change.commit()
    }

    /// Only bookmarks have an icon.
    pub fn set_icon(&self, url: &str, icon: Option<&str>) -> Result<()> {
        self.0.execute("UPDATE page SET icon = ?2 WHERE url = ?1 AND bookmark", params![url, icon])?;
        Ok(())
    }

    /// The bookmarks used most.
    pub fn favourites(&self, limit: usize) -> Result<Vec<Favourite>> {
        let mut statement = self.0.prepare(
            "SELECT url, coalesce(name, title), icon FROM page WHERE bookmark
             ORDER BY visits DESC, place, title, url LIMIT ?1",
        )?;
        let pages = statement.query_map([limit as i64], |row| {
            Ok(Favourite { url: row.get(0)?, title: row.get(1)?, icon: row.get(2)? })
        })?;
        pages.collect()
    }

    /// Returns how many were not bookmarks before, and how many that were outside of any folder got into one.
    // ponytail: an address is one bookmark, so of two in different folders the first counts
    pub fn add_bookmarks(&self, pages: &[Imported]) -> Result<(usize, usize)> {
        let change = self.0.unchecked_transaction()?;
        let (mut added, mut moved) = (0, 0);
        let first = self.next_position()?;
        for (position, Imported { url, title, folders }) in (first..).zip(pages) {
            let known = change
                .query_row("SELECT folder FROM page WHERE url = ?1 AND bookmark", [url], |row| row.get(0))
                .optional()?;
            if known.is_some_and(|folder: i64| folder != 0 || folders.is_empty()) {
                continue;
            }
            let folder = self.folder_at(folders)?;
            if known.is_some() {
                change.execute(
                    "UPDATE page SET folder = ?2, place = ?3 WHERE url = ?1",
                    params![url, folder, position],
                )?;
                moved += 1;
                continue;
            }
            change.execute(
                "INSERT INTO page (url, title, text, bookmark, folder, place) VALUES (?1, ?2, '', 1, ?3, ?4)
                 ON CONFLICT (url) DO UPDATE
                 SET bookmark = 1, folder = excluded.folder, place = excluded.place",
                params![url, title, folder, position],
            )?;
            self.name_bookmark(url, title)?;
            added += 1;
        }
        change.commit()?;
        Ok((added, moved))
    }

    /// The folder with these names around it and its own last; makes those that are missing.
    fn folder_at(&self, names: &[String]) -> Result<i64> {
        names.iter().try_fold(0, |parent, name| {
            let known = self
                .0
                .query_row(
                    "SELECT id FROM folder WHERE parent = ?1 AND name = ?2",
                    params![parent, name],
                    |row| row.get(0),
                )
                .optional()?;
            if let Some(id) = known {
                return Ok(id);
            }
            self.0.execute("INSERT INTO folder (parent, name) VALUES (?1, ?2)", params![parent, name])?;
            Ok(self.0.last_insert_rowid())
        })
    }

    pub fn kept(&self) -> Result<Kept> {
        let (folders, bookmarks) = self.bookmarks()?;
        let around = |mut id: i64| {
            let mut names = Vec::new();
            while let Some(folder) = folders.iter().find(|folder| folder.id == id) {
                names.insert(0, folder.name.clone());
                id = folder.parent;
            }
            names
        };
        let icons =
            bookmarks.iter().filter_map(|page| Some((page.url.clone(), page.icon.clone()?))).collect();
        let bookmarks = bookmarks
            .into_iter()
            .map(|page| Imported { folders: around(page.folder), url: page.url, title: page.title })
            .collect();
        let mut later = self.0.prepare("SELECT url, title, later FROM page WHERE later IS NOT NULL")?;
        let later = later.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        let mut marks =
            self.0.prepare("SELECT url, title, quote, exact, before, after, note FROM mark ORDER BY id")?;
        let marks = marks.query_map([], |row| {
            let mut mark = <[String; 7]>::default();
            for (at, text) in mark.iter_mut().enumerate() {
                *text = row.get(at)?;
            }
            Ok(mark)
        })?;
        Ok(Kept {
            bookmarks,
            icons,
            later: later.collect::<Result<_>>()?,
            marks: marks.collect::<Result<_>>()?,
        })
    }

    /// Adds what a backup holds; what is here already stays as it is.
    pub fn take_back(&self, kept: &Kept) -> Result<()> {
        self.add_bookmarks(&kept.bookmarks)?;
        let change = self.0.unchecked_transaction()?;
        for icon in &kept.icons {
            change.execute(
                "UPDATE page SET icon = ?2 WHERE url = ?1 AND bookmark AND icon IS NULL",
                [&icon.0, &icon.1],
            )?;
        }
        for (url, title, when) in &kept.later {
            change.execute(
                "INSERT INTO page (url, title, text, later) VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT (url) DO UPDATE SET later = coalesce(later, excluded.later)",
                params![url, title, searchable(title, url), when],
            )?;
        }
        for mark in &kept.marks {
            change.execute(
                "INSERT INTO mark (url, title, quote, exact, before, after, note) SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7
                 WHERE NOT EXISTS (SELECT 1 FROM mark WHERE (url, exact, before, after) = (?1, ?4, ?5, ?6))",
                params_from_iter(mark),
            )?;
        }
        change.commit()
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
            "SELECT url, coalesce(name, title), bookmark FROM page WHERE (bookmark OR visits > 0) {}
             ORDER BY {order}, last DESC, title LIMIT 200",
            "AND instr(text, ?) ".repeat(words.len()),
        );
        let mut statement = self.0.prepare(&sql)?;
        statement.query_map(params_from_iter(words), read_page)?.collect()
    }

    /// The visited pages that contain every word of `query`, the latest first.
    pub fn history(&self, query: &str, limit: usize) -> Result<Vec<Visit>> {
        let query = query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let sql = format!(
            "SELECT url, title, date(last, 'localtime'), strftime('%H:%M', last, 'localtime') FROM page
             WHERE visits > 0 {} ORDER BY last DESC, url LIMIT {limit}",
            "AND instr(text, ?) ".repeat(words.len()),
        );
        let mut statement = self.0.prepare(&sql)?;
        let visits = statement.query_map(params_from_iter(words), |row| {
            Ok(Visit { url: row.get(0)?, title: row.get(1)?, day: row.get(2)?, time: row.get(3)? })
        })?;
        visits.collect()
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
            "SELECT url, coalesce(name, title), bookmark FROM page WHERE later IS NOT NULL ORDER BY later DESC, url",
        )?;
        statement.query_map([], read_page)?.collect()
    }

    /// Returns its number.
    pub fn mark(&self, url: &str, title: &str, passage: &Passage) -> Result<i64> {
        let Passage { quote, exact, before, after } = passage;
        self.0.execute(
            "INSERT INTO mark (url, title, quote, exact, before, after) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            [without_fragment(url), title, quote, exact, before, after],
        )?;
        Ok(self.0.last_insert_rowid())
    }

    /// The highlighted passages of a page.
    pub fn passages(&self, url: &str) -> Result<Vec<Passage>> {
        let mut statement =
            self.0.prepare("SELECT quote, exact, before, after FROM mark WHERE url = ?1 ORDER BY id")?;
        let passages = statement.query_map([without_fragment(url)], |row| {
            Ok(Passage { quote: row.get(0)?, exact: row.get(1)?, before: row.get(2)?, after: row.get(3)? })
        })?;
        passages.collect()
    }

    /// All of them, the page with the newest one first.
    pub fn marks(&self) -> Result<Vec<Mark>> {
        let mut statement = self.0.prepare(
            "SELECT id, url, title, quote, note FROM mark
             ORDER BY max(id) OVER (PARTITION BY url) DESC, id",
        )?;
        let marks = statement.query_map([], |row| {
            Ok(Mark {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                quote: row.get(3)?,
                note: row.get(4)?,
            })
        })?;
        marks.collect()
    }

    pub fn set_note(&self, id: i64, note: &str) -> Result<()> {
        self.0.execute("UPDATE mark SET note = ?2 WHERE id = ?1", params![id, note])?;
        Ok(())
    }

    pub fn page_of_mark(&self, id: i64) -> Result<Option<String>> {
        self.0.query_row("SELECT url FROM mark WHERE id = ?1", [id], |row| row.get(0)).optional()
    }

    pub fn unmark(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM mark WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Removes a page from both history and bookmarks.
    pub fn forget(&self, url: &str) -> Result<()> {
        self.remove_bookmark(url)?;
        self.forget_visit(url)
    }

    /// Removes a page from the history only.
    pub fn forget_visit(&self, url: &str) -> Result<()> {
        self.0.execute("UPDATE page SET visits = 0, last = 0 WHERE url = ?1", [url])?;
        self.0.execute("DELETE FROM page WHERE url = ?1 AND NOT bookmark AND later IS NULL", [url])?;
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
    /// `part` is a selector; without one it is the whole page.
    pub fn watch(&self, url: &str, title: &str, part: &str) -> Result<()> {
        self.0.execute(
            "INSERT INTO watch (url, title, part) VALUES (?1, ?2, ?3)
             ON CONFLICT (url, part) DO UPDATE SET text = NULL, old = NULL, due = 0, lost = 0",
            [url, title, part],
        )?;
        Ok(())
    }

    pub fn unwatch(&self, id: i64) -> Result<()> {
        self.0.execute("DELETE FROM watch WHERE id = ?1", [id])?;
        Ok(())
    }

    /// Those that changed come first.
    pub fn watched(&self) -> Result<Vec<Watch>> {
        let mut statement = self.0.prepare(
            "SELECT id, url, title, part <> '', substr(text, 1, 80), substr(old, 1, 80), lost FROM watch
             ORDER BY old IS NULL, title, id",
        )?;
        let read = |row: &Row| {
            Ok(Watch {
                id: row.get(0)?,
                url: row.get(1)?,
                title: row.get(2)?,
                is_part: row.get(3)?,
                text: row.get(4)?,
                old: row.get(5)?,
                lost: row.get(6)?,
            })
        };
        statement.query_map([], read)?.collect()
    }

    /// The number, address and part of the next one to look at. If nothing comes of it, it is due again in an hour.
    pub fn next_watch(&self) -> Result<Option<(i64, String, String)>> {
        let query = "UPDATE watch SET due = unixepoch() + 3600
             WHERE id = (SELECT id FROM watch WHERE due <= unixepoch() ORDER BY due, id LIMIT 1)
             RETURNING id, url, part";
        self.0.query_row(query, [], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))).optional()
    }

    /// Notes what a page says today, and returns whether that is a change.
    pub fn looked(&self, id: i64, text: Option<&str>) -> Result<bool> {
        let Some(text) = text else {
            self.0.execute("UPDATE watch SET lost = 1 WHERE id = ?1", [id])?;
            return Ok(false);
        };
        let changed = "UPDATE watch SET old = coalesce(old, text) WHERE id = ?1 AND text <> ?2";
        let changed = self.0.execute(changed, params![id, text])? > 0;
        let now = "UPDATE watch SET text = ?2, lost = 0, due = unixepoch() + 86400 WHERE id = ?1";
        self.0.execute(now, params![id, text])?;
        Ok(changed)
    }

    /// The user knows of the change.
    pub fn calm(&self, id: i64) -> Result<()> {
        self.0.execute("UPDATE watch SET old = NULL WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn clear_history(&self) -> Result<()> {
        self.0.execute_batch(
            "DELETE FROM page WHERE NOT bookmark AND later IS NULL; UPDATE page SET visits = 0, last = 0;
             DELETE FROM blocked;",
        )
    }

    pub fn session(&self) -> Result<Vec<SavedWindow>> {
        let mut statement = self.0.prepare(
            "SELECT url, coalesce(title, ''), active, pinned, session.icon, tab_group, in_window FROM session LEFT JOIN page USING (url) ORDER BY position",
        )?;
        let mut windows = BTreeMap::<u32, SavedWindow>::new();
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            windows.entry(row.get(6)?).or_default().tabs.push(SavedTab {
                url: row.get(0)?,
                title: row.get(1)?,
                active: row.get(2)?,
                pinned: row.get(3)?,
                icon: row.get(4)?,
                group: row.get(5)?,
            });
        }
        let mut statement =
            self.0.prepare("SELECT number, x, y, width, height, maximised FROM session_window")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let place = Place {
                x: row.get(1)?,
                y: row.get(2)?,
                width: row.get(3)?,
                height: row.get(4)?,
                maximised: row.get(5)?,
            };
            // An older version saves its tabs and leaves the places of ours.
            let number = row.get(0)?;
            if number == 0 || windows.contains_key(&number) {
                windows.entry(number).or_default().place = Some(place);
            }
        }
        Ok(windows.into_values().collect())
    }

    /// Replaces the saved windows with their tabs.
    pub fn save_session(&self, windows: &[SavedWindow]) -> Result<()> {
        let change = self.0.unchecked_transaction()?;
        change.execute_batch("DELETE FROM session; DELETE FROM session_window")?;
        for (number, window) in (0u32..).zip(windows) {
            if let Some(Place { x, y, width, height, maximised }) = window.place {
                change.execute(
                    "INSERT INTO session_window VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![number, x, y, width, height, maximised],
                )?;
            }
            for tab in &window.tabs {
                change.execute(
                    "INSERT INTO session (url, active, pinned, icon, tab_group, in_window) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                    params![tab.url, tab.active, tab.pinned, tab.icon, tab.group, number],
                )?;
            }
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

/// The place within the page.
fn without_fragment(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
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
    fn a_watched_page_tells_of_a_change_once() {
        let store = Store::prepare(Connection::open_in_memory().unwrap()).unwrap();
        store.watch("https://a.hu/", "A", "#price").unwrap();
        let (id, url, part) = store.next_watch().unwrap().unwrap();
        assert_eq!((url.as_str(), part.as_str()), ("https://a.hu/", "#price"));
        assert_eq!(store.next_watch().unwrap(), None);
        assert!(!store.looked(id, Some("100 Ft")).unwrap());
        assert!(!store.looked(id, Some("100 Ft")).unwrap());
        assert!(!store.looked(id, None).unwrap());
        assert!(store.watched().unwrap()[0].lost);
        assert!(store.looked(id, Some("90 Ft")).unwrap());
        assert!(store.looked(id, Some("80 Ft")).unwrap());
        let found = store.watched().unwrap().remove(0);
        assert_eq!((found.old.as_deref(), found.text.as_deref()), (Some("100 Ft"), Some("80 Ft")));
        assert!(!found.lost);
        store.calm(id).unwrap();
        assert_eq!(store.watched().unwrap()[0].old, None);
        store.unwatch(id).unwrap();
        assert_eq!(store.watched().unwrap(), []);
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
    fn highlights_belong_to_the_page_wherever_it_was_scrolled() {
        let store = Store::in_memory().unwrap();
        let passage = |exact: &str| Passage {
            quote: exact.into(),
            exact: exact.into(),
            before: String::new(),
            after: "x".into(),
        };
        let first = store.mark("https://a.hu/#top", "A", &passage("one")).unwrap();
        store.mark("https://b.hu/", "B", &passage("two")).unwrap();
        let third = store.mark("https://a.hu/", "A", &passage("three")).unwrap();
        store.set_note(third, "note").unwrap();

        assert_eq!(store.passages("https://a.hu/#end").unwrap(), [passage("one"), passage("three")]);
        let list = |store: &Store| -> Vec<_> {
            store.marks().unwrap().into_iter().map(|mark| mark.quote + ":" + &mark.note).collect()
        };
        assert_eq!(list(&store), ["one:", "three:note", "two:"]);
        store.clear_history().unwrap();
        assert_eq!(store.page_of_mark(first).unwrap().as_deref(), Some("https://a.hu/"));
        store.unmark(first).unwrap();
        assert_eq!(store.page_of_mark(first).unwrap(), None);
        assert_eq!(
            list(&store),
            ["two:", "three:note"].map(String::from).into_iter().rev().collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_visited_page_without_a_title_gets_one_when_bookmarked() {
        let store = Store::in_memory().unwrap();
        store.visit("https://map.hu/#5").unwrap();
        store.toggle_bookmark("https://map.hu/#5", "Map").unwrap();
        assert_eq!(store.bookmarks().unwrap().1[0].title, "Map");
        store.toggle_bookmark("https://map.hu/#5", "Map").unwrap();
        store.toggle_bookmark("https://map.hu/#5", "").unwrap();
        assert_eq!(store.bookmarks().unwrap().1[0].title, "Map");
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
    fn a_backup_brings_everything_to_another_computer_once() {
        let store = Store::in_memory().unwrap();
        let inside = |url: &str, folders: &[&str]| Imported {
            url: url.into(),
            title: format!("name of {url}"),
            folders: folders.iter().map(|name| (*name).into()).collect(),
        };
        store
            .add_bookmarks(&[inside("https://a.hu/", &["Work", "Deep"]), inside("https://b.hu/", &[])])
            .unwrap();
        store.set_icon("https://a.hu/", Some("data:x")).unwrap();
        store.visit("https://seen.hu/").unwrap();
        store.save_later("https://later.hu/", "Later").unwrap();
        let passage = |exact: &str| Passage {
            quote: "q".into(),
            exact: exact.into(),
            before: String::new(),
            after: String::new(),
        };
        let id = store.mark("https://m.hu/", "M", &passage("one")).unwrap();
        store.set_note(id, "note").unwrap();
        let kept: Kept =
            serde_json::from_str(&serde_json::to_string(&store.kept().unwrap()).unwrap()).unwrap();

        let other = Store::in_memory().unwrap();
        other.mark("https://m.hu/", "M", &passage("two")).unwrap();
        for _ in 0..2 {
            other.take_back(&kept).unwrap();
            assert_eq!(other.marks().unwrap().len(), 2);
        }
        let now = other.kept().unwrap();
        assert_eq!((now.bookmarks, now.icons, now.later), (kept.bookmarks, kept.icons, kept.later));
        assert_eq!(now.marks[1], kept.marks[0]);
        assert!(other.history("", 9).unwrap().is_empty(), "the history stays at home");
        assert_eq!(urls(&other, "name of"), ["https://a.hu/", "https://b.hu/"]);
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
        let pages = ["https://new.hu/", "https://both.hu/", "https://new.hu/"].map(|url| from(url, &[]));
        assert_eq!(store.add_bookmarks(&pages).unwrap(), (2, 0));
        assert_eq!(store.add_bookmarks(&pages).unwrap(), (0, 0));
        assert_eq!(urls(&store, ""), ["https://both.hu/", "https://seen.hu/", "https://new.hu/"]);
        assert_eq!(urls(&store, "t new"), ["https://new.hu/"]);
    }

    fn from(url: &str, folders: &[&str]) -> Imported {
        let folders = folders.iter().map(|name| (*name).into()).collect();
        Imported { url: url.into(), title: "T".into(), folders }
    }

    /// The addresses in a folder, in their order.
    fn inside(store: &Store, folder: i64) -> Vec<String> {
        let pages = store.bookmarks().unwrap().1.into_iter();
        pages.filter(|page| page.folder == folder).map(|page| page.url).collect()
    }

    #[test]
    fn a_second_import_brings_the_folders_and_nothing_twice() {
        let store = Store::in_memory().unwrap();
        store.add_bookmarks(&["a", "b", "c"].map(|url| from(url, &[]))).unwrap();
        let pages = [from("b", &["Work", "Rust"]), from("a", &["Work"]), from("d", &["Work", "Rust"])];
        assert_eq!(store.add_bookmarks(&pages).unwrap(), (1, 2));
        assert_eq!(store.add_bookmarks(&pages).unwrap(), (0, 0));
        let folders = store.bookmarks().unwrap().0;
        assert_eq!(folders.len(), 2);
        let (rust, work) = (&folders[0], &folders[1]);
        assert_eq!((rust.parent, work.parent), (work.id, 0));
        assert_eq!([0, work.id, rust.id].map(|id| inside(&store, id).concat()), ["c", "a", "bd"]);
    }

    #[test]
    fn bookmarks_are_named_ordered_and_put_into_folders() {
        let store = Store::in_memory().unwrap();
        for url in ["https://a.hu/", "https://b.hu/", "https://c.hu/"] {
            store.toggle_bookmark(url, "Title").unwrap();
        }
        store.place_bookmark("https://c.hu/", 0, 0).unwrap();
        store.place_bookmark("https://b.hu/", 0, 99).unwrap();
        assert_eq!(inside(&store, 0), ["https://c.hu/", "https://a.hu/", "https://b.hu/"]);

        store.name_bookmark("https://a.hu/", " Ősz ").unwrap();
        store.visit("https://a.hu/").unwrap();
        store.set_title("https://a.hu/", "New title").unwrap();
        assert_eq!(store.find("ősz new").unwrap()[0].title, "Ősz", "the user's name stays");

        store.add_folder("Outer", 0).unwrap();
        store.add_folder("Inner", 1).unwrap();
        store.add_folder("Lost", 77).unwrap();
        store.change_folder(1, "Outer", 2).unwrap();
        assert_eq!(store.bookmarks().unwrap().0.iter().map(|f| f.parent).collect::<Vec<_>>(), [1, 0]);
        store.place_bookmark("https://a.hu/", 2, 0).unwrap();
        store.place_bookmark("https://b.hu/", 77, 0).unwrap();
        assert_eq!((store.count_in_folder(1).unwrap(), inside(&store, 0).len()), (1, 2));

        store.remove_folder(1).unwrap();
        assert!(store.bookmarks().unwrap().0.is_empty());
        assert!(!store.is_bookmarked("https://a.hu/").unwrap());
        assert_eq!(urls(&store, "new title"), ["https://a.hu/"], "it stays in the history");
        store.remove_folder(0).unwrap();
        assert_eq!(inside(&store, 0).len(), 2);
    }

    #[test]
    fn the_history_is_listed_by_day_and_forgets_single_pages() {
        let store = Store::in_memory().unwrap();
        for url in ["https://old.hu/", "https://new.hu/", "https://kept.hu/"] {
            store.visit(url).unwrap();
        }
        store.0.execute("UPDATE page SET last = last - 2 WHERE url LIKE '%old%'", []).unwrap();
        store.toggle_bookmark("https://kept.hu/", "Kept").unwrap();
        let list = |query, limit| -> Vec<_> {
            store.history(query, limit).unwrap().into_iter().map(|visit| visit.url).collect()
        };
        assert_eq!(list("", 9).last().unwrap(), "https://old.hu/");
        assert_eq!((list("", 2).len(), list("OLD", 9).len()), (2, 1));
        let visits = store.history("", 9).unwrap();
        assert!(visits[0].day > visits[2].day && visits[0].time.len() == 5);

        store.forget_visit("https://new.hu/").unwrap();
        store.forget_visit("https://kept.hu/").unwrap();
        assert_eq!(list("", 9), ["https://old.hu/"]);
        assert!(store.is_bookmarked("https://kept.hu/").unwrap());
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
        let expected = SavedWindow { place: None, tabs: vec![expected] };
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

        let place = Place { x: -1900, y: 20, width: 800, height: 600, maximised: true };
        let window = |place, tabs: &[SavedTab]| SavedWindow { place, tabs: tabs.to_vec() };
        store.save_session(&[window(None, &[tab("https://z.hu/", "", false)])]).unwrap();
        let first = [tab("https://b.hu/", "", false), tab("https://a.hu/", "", true)];
        let second = window(Some(Place::default()), &[tab("https://b.hu/", "", true)]);
        store.save_session(&[window(Some(place), &first), second.clone()]).unwrap();
        let titled = [tab("https://b.hu/", "", false), tab("https://a.hu/", "A", true)];
        assert_eq!(store.session().unwrap(), [window(Some(place), &titled), second]);

        // As version 0.2.0 does it.
        store
            .0
            .execute_batch(
                "DELETE FROM session; INSERT INTO session (url, active) VALUES ('https://c.hu/', 0)",
            )
            .unwrap();
        assert_eq!(store.session().unwrap(), [window(Some(place), &[tab("https://c.hu/", "", false)])]);
    }
}
