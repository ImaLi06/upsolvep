//! Application layer: global state plus the actions the UI can trigger.
//!
//! An action calls the repositories, reloads what changed and, on error,
//! turns it into a message for the user and leaves the state as it was.
//! Depends on `db` and `model`; never on `ui`.
//!
//!   mod.rs       state, startup, cursor, reload
//!   problems.rs  actions on problems
//!   filters.rs   actions on the active filter
//!   notes.rs     actions on notes

mod filters;
mod notes;
mod problems;

use std::collections::HashMap;

use rusqlite::Connection;

use crate::db;
use crate::error::{Error, Result};
use crate::model::{Category, Contest, Filter, Note, Platform, Problem, Topic};

pub struct App {
    /// Private: the UI can read the state but cannot reach the database.
    /// (`problems.rs` and `filters.rs` are child modules, so they can.)
    conn: Connection,

    /// Catalog (seeded, read-only) and contests: loaded once at startup.
    pub platforms: Vec<Platform>,
    pub categories: Vec<Category>,
    pub topics: Vec<Topic>,
    pub contests: Vec<Contest>,

    /// The active filter.
    pub filter: Filter,
    /// The filter active on startup.
    pub default_filter_id: i64,
    /// Saved (non-default) filters, by name.
    pub saved_filters: Vec<Filter>,
    /// Problems matching the active filter.
    pub problems: Vec<Problem>,
    /// Selected row in `problems`.
    pub cursor: usize,
    /// The name of every problem by id, also those the filter hides: notes
    /// show the problems they link to.
    pub problem_names: HashMap<i64, String>,

    /// Every note, most recently edited first.
    pub notes: Vec<Note>,
    /// Selected row in `notes`.
    pub note_cursor: usize,

    /// Error / info shown to the user; empty = none.
    pub message: String,
    pub quit: bool,
}

impl App {
    /// Load everything the UI needs from an open database: catalog,
    /// contests, default filter, saved filters, problems and notes.
    pub fn new(conn: Connection) -> Result<App> {
        let filter = db::filter::get_default(&conn)?; // active on startup
        Ok(App {
            platforms: db::catalog::platforms(&conn)?,
            categories: db::catalog::categories(&conn)?,
            topics: db::catalog::topics(&conn)?,
            contests: db::contest::load(&conn)?,
            default_filter_id: filter.id,
            saved_filters: db::filter::load_saved(&conn)?,
            problems: db::problem::load(&conn, &filter)?,
            filter,
            cursor: 0,
            problem_names: db::problem::names(&conn)?,
            notes: db::note::load(&conn)?,
            note_cursor: 0,
            message: String::new(),
            quit: false,
            conn,
        })
    }

    /// The selected problem, or `None` if the list is empty.
    pub fn selected(&self) -> Option<&Problem> {
        self.problems.get(self.cursor)
    }

    /// Move the cursor by `delta` rows, clamped to the list.
    pub fn move_cursor(&mut self, delta: isize) {
        let Some(last) = self.problems.len().checked_sub(1) else {
            return; // empty list
        };
        self.cursor = self.cursor.saturating_add_signed(delta).min(last);
    }

    /// Put `what: <error>` in the message line.
    fn report(&mut self, what: &str, e: &Error) {
        self.message = format!("{what}: {e}");
    }

    /// Id of the selected problem, to keep the cursor on it after a reload.
    fn selected_id(&self) -> Option<i64> {
        self.selected().map(|p| p.id)
    }

    /// Reload the problems with the active filter. The cursor stays on
    /// problem `keep_id` if it is still listed; otherwise it keeps its row,
    /// clamped to the new length. On error the old list is kept and the
    /// message is set.
    fn reload(&mut self, keep_id: Option<i64>) {
        match db::problem::load(&self.conn, &self.filter) {
            Ok(fresh) => self.problems = fresh,
            Err(e) => return self.report("Cannot load problems", &e),
        }
        let kept = keep_id.and_then(|id| self.problems.iter().position(|p| p.id == id));
        self.cursor = match kept {
            Some(row) => row,
            None => self.cursor.min(self.problems.len().saturating_sub(1)),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An app on a fresh in-memory database.
    pub(super) fn app() -> App {
        App::new(db::open_in_memory().unwrap()).unwrap()
    }

    /// A valid new problem (no topics, first platform).
    pub(super) fn problem(app: &App, name: &str) -> Problem {
        Problem {
            name: name.into(),
            url: "https://example.com".into(),
            platform_id: app.platforms[0].id,
            ..Problem::default()
        }
    }

    #[test]
    fn starts_with_catalog_and_default_filter() {
        let app = app();
        assert!(!app.platforms.is_empty() && !app.categories.is_empty() && !app.topics.is_empty());
        assert!(app.filter.is_default);
        assert_eq!(app.default_filter_id, app.filter.id);
        assert!(app.problems.is_empty() && app.selected().is_none());
        assert!(app.message.is_empty() && !app.quit);
    }

    #[test]
    fn cursor_is_clamped() {
        let mut app = app();
        app.move_cursor(1); // empty list: nothing happens
        assert_eq!(app.cursor, 0);

        for name in ["A", "B", "C"] {
            assert!(app.save_problem(&problem(&app, name)));
        }
        app.cursor = 0;
        app.move_cursor(10);
        assert_eq!(app.cursor, 2);
        app.move_cursor(-1);
        assert_eq!(app.selected().unwrap().name, "B");
        app.move_cursor(-10);
        assert_eq!(app.cursor, 0);
    }
}
