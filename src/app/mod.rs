//! Application layer: global state plus the actions the UI can trigger.
//!
//! An action calls the repositories and reloads what changed. On error it
//! returns the error and leaves the state as it was; `ui::message` words
//! it for the user. (Problem and note actions still set the message
//! themselves until R4.3 and R4.4.) Depends on `db` and `model`; never on
//! `ui`.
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
use crate::model::{Category, Contest, Filter, Id, Note, Platform, Problem, Topic};

/// What an action that wrote to the database returns: its `value`, and the
/// error of a reload that failed after the write.
///
/// The write is kept either way. With `stale` set, part of the state still
/// shows the data from before it (a list, or the active filter: see
/// [`App::delete_saved_filter`]); the UI must report it, not hide it.
#[derive(Debug)]
#[must_use]
pub struct Done<T = ()> {
    pub value: T,
    /// The first reload that failed, if any.
    pub stale: Option<Error>,
}

impl<T> Done<T> {
    /// `value`, with the first error among `reloads` (every reload has run
    /// by then, so a failed one does not stop the others).
    fn new(value: T, reloads: impl IntoIterator<Item = Result<()>>) -> Done<T> {
        Done {
            value,
            stale: reloads.into_iter().find_map(Result::err),
        }
    }

    /// The value, after checking that every reload worked.
    #[cfg(test)]
    pub fn fresh(self) -> T {
        assert!(self.stale.is_none(), "a reload failed: {:?}", self.stale);
        self.value
    }
}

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
    pub default_filter_id: Id<Filter>,
    /// Saved (non-default) filters, by name.
    pub saved_filters: Vec<Filter>,
    /// Problems matching the active filter.
    pub problems: Vec<Problem>,
    /// Selected row in `problems`.
    pub cursor: usize,
    /// The name of every problem by id, also those the filter hides: notes
    /// show the problems they link to.
    pub problem_names: HashMap<Id<Problem>, String>,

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
            platforms: db::catalog::load_platforms(&conn)?,
            categories: db::catalog::load_categories(&conn)?,
            topics: db::catalog::load_topics(&conn)?,
            contests: db::contest::load(&conn)?,
            default_filter_id: filter.id,
            saved_filters: db::filter::load_saved(&conn)?,
            problems: db::problem::load(&conn, &filter.selection)?,
            filter,
            cursor: 0,
            problem_names: db::problem::load_names(&conn)?,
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
    fn selected_id(&self) -> Option<Id<Problem>> {
        self.selected().map(|p| p.id)
    }

    /// Reload the problems with the active filter. The cursor stays on
    /// problem `keep_id` if it is still listed; otherwise it keeps its row,
    /// clamped to the new length. On error nothing changes.
    fn reload(&mut self, keep_id: Option<Id<Problem>>) -> Result<()> {
        let fresh = db::problem::load(&self.conn, &self.filter.selection)?;
        self.set_problems(fresh, keep_id);
        Ok(())
    }

    /// List `fresh`, with the cursor on problem `keep_id` if it is listed,
    /// otherwise on the same row, clamped.
    fn set_problems(&mut self, fresh: Vec<Problem>, keep_id: Option<Id<Problem>>) {
        let kept = keep_id.and_then(|id| fresh.iter().position(|p| p.id == id));
        self.cursor = cursor_after_reload(kept, self.cursor, fresh.len());
        self.problems = fresh;
    }

    /// Reload the problems, or report why they could not be loaded.
    // Temporary: removed once every action returns its errors (R4.2–R4.4).
    fn reload_or_report(&mut self, keep_id: Option<Id<Problem>>) {
        if let Err(e) = self.reload(keep_id) {
            self.report("Cannot load problems", &e);
        }
    }
}

/// Row of the cursor in a reloaded list of `len` rows: `kept` (the row of
/// the item it was on) if it is still listed, otherwise row `old`, clamped.
fn cursor_after_reload(kept: Option<usize>, old: usize, len: usize) -> usize {
    kept.unwrap_or_else(|| old.min(len.saturating_sub(1)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{NoteFields, ProblemFields};

    /// An app on a fresh in-memory database.
    pub(super) fn app() -> App {
        App::new(db::open_in_memory().unwrap()).unwrap()
    }

    /// A valid new problem (no topics, first platform).
    pub(super) fn problem(app: &App, name: &str) -> ProblemFields {
        ProblemFields {
            url: "https://example.com".into(),
            ..ProblemFields::named(name, app.platforms[0].id)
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
            assert!(app.save_problem(None, &problem(&app, name)));
        }
        app.cursor = 0;
        app.move_cursor(10);
        assert_eq!(app.cursor, 2);
        app.move_cursor(-1);
        assert_eq!(app.selected().unwrap().fields.name, "B");
        app.move_cursor(-10);
        assert_eq!(app.cursor, 0);
    }

    /// Names of the listed problems, in list order.
    fn names(app: &App) -> Vec<&str> {
        app.problems
            .iter()
            .map(|p| p.fields.name.as_str())
            .collect()
    }

    /// An app listing the problems named in `list` (sorted by name), cursor
    /// on row 0.
    fn app_with(list: &[&str]) -> App {
        let mut app = app();
        for name in list {
            assert!(app.save_problem(None, &problem(&app, name)));
        }
        app.cursor = 0;
        app
    }

    #[test]
    fn new_loads_stored_data() {
        let mut conn = db::open_in_memory().unwrap();
        let platform_id = db::catalog::load_platforms(&conn).unwrap()[0].id;
        let p = ProblemFields::named("A", platform_id);
        let problem_id = db::problem::create(&mut conn, &p).unwrap();
        let note = NoteFields {
            title: "N".into(),
            ..NoteFields::default()
        };
        let note_id = db::note::create(&mut conn, &note).unwrap();
        let filter = db::filter::get_default(&conn).unwrap();
        let filter_id = db::filter::create(&mut conn, "Mine", &filter.selection).unwrap();

        let app = App::new(conn).unwrap();
        assert_eq!(app.problems.len(), 1);
        assert_eq!(app.problems[0].id, problem_id);
        assert_eq!(app.problem_names[&problem_id], "A");
        assert_eq!(app.notes.len(), 1);
        assert_eq!(app.notes[0].id, note_id);
        assert_eq!(app.saved_filters.len(), 1);
        assert_eq!(app.saved_filters[0].id, filter_id);
        assert_eq!((app.cursor, app.note_cursor), (0, 0));
    }

    #[test]
    fn problem_names_include_hidden_problems() {
        let mut app = app();
        let mut unsolved = app.filter.selection.clone();
        unsolved.status = crate::model::FilterStatus::Unsolved;
        app.apply_filter(&unsolved).unwrap().fresh();
        // Saved while the filter hides it, so the names are rebuilt after.
        let solved = ProblemFields {
            solved: true,
            ..problem(&app, "A")
        };
        assert!(app.save_problem(None, &solved));
        assert!(app.problems.is_empty());
        assert_eq!(
            app.problem_names.values().collect::<Vec<_>>(),
            ["A"],
            "the hidden problem is named"
        );
    }

    #[test]
    fn reload_keeps_cursor_on_same_problem() {
        let mut app = app_with(&["B", "C"]);
        app.cursor = 1; // C
        let id = app.selected_id();
        let a = problem(&app, "A"); // sorts first: C moves to row 2
        db::problem::create(&mut app.conn, &a).unwrap();
        app.reload(id).unwrap();
        assert_eq!(names(&app), ["A", "B", "C"]);
        assert_eq!(app.selected().unwrap().fields.name, "C");
    }

    #[test]
    fn reload_keeps_row_when_problem_is_gone() {
        let mut app = app_with(&["A", "B", "C"]);
        app.cursor = 1; // B
        let id = app.selected_id();
        db::problem::delete(&app.conn, id.unwrap()).unwrap();
        app.reload(id).unwrap();
        assert_eq!(app.cursor, 1);
        assert_eq!(app.selected().unwrap().fields.name, "C");
    }

    #[test]
    fn reload_clamps_cursor_to_shorter_list() {
        let mut app = app_with(&["A", "B", "C"]);
        app.cursor = 2; // C, the last row
        let id = app.selected_id();
        db::problem::delete(&app.conn, id.unwrap()).unwrap();
        app.reload(id).unwrap();
        assert_eq!(app.cursor, 1);
        assert_eq!(app.selected().unwrap().fields.name, "B");
    }

    #[test]
    fn reload_of_empty_list_puts_cursor_at_zero() {
        let mut app = app_with(&["A", "B"]);
        app.cursor = 1;
        for p in app.problems.clone() {
            db::problem::delete(&app.conn, p.id).unwrap();
        }
        app.reload(None).unwrap();
        assert!(app.problems.is_empty());
        assert_eq!(app.cursor, 0);
        assert!(app.selected().is_none());
    }

    #[test]
    fn failed_reload_returns_error_and_keeps_old_list() {
        let mut app = app_with(&["A", "B"]);
        app.cursor = 1;
        // Break the next load: the problem table is gone.
        app.conn.execute_batch("DROP TABLE problem").unwrap();
        assert!(matches!(app.reload(None), Err(Error::Db(_))));
        assert_eq!(names(&app), ["A", "B"]);
        assert_eq!(app.cursor, 1);
    }

    #[test]
    fn cursor_after_reload_prefers_kept_row() {
        assert_eq!(cursor_after_reload(Some(3), 1, 5), 3);
        assert_eq!(cursor_after_reload(None, 1, 5), 1);
        assert_eq!(cursor_after_reload(None, 7, 5), 4);
        assert_eq!(cursor_after_reload(None, 2, 0), 0);
    }
}
