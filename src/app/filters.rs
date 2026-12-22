//! Actions on the active filter and on saved filters.

use super::{App, Done};
use crate::db;
use crate::error::{Error, Result};
use crate::model::{Filter, Id, Problem, Selection};

impl App {
    /// Status of the active filter: all -> unsolved -> solved -> all.
    ///
    /// # Errors
    ///
    /// As [`App::apply_filter`]; then nothing changes.
    pub fn cycle_status(&mut self) -> Result<Done> {
        let mut edited = self.filter.selection.clone();
        edited.status = edited.status.next();
        self.apply_filter(&edited)
    }

    /// Store `edited` as the selection of the active filter (the filter
    /// popup edits a copy and calls this when it closes), then reload the
    /// problems. Nothing is written if it did not change.
    ///
    /// # Errors
    ///
    /// - `Error::NotFound` if the active filter no longer exists.
    /// - `Error::InvalidLink` if a category or topic does not exist.
    /// - `Error::Db` for any other database failure.
    ///
    /// On error nothing changes.
    pub fn apply_filter(&mut self, edited: &Selection) -> Result<Done> {
        if self.filter.selection == *edited {
            return Ok(Done::new((), []));
        }
        db::filter::set_selection(&mut self.conn, self.filter.id, edited)?;
        self.filter.selection = edited.clone();
        Ok(Done::new((), [self.reload(self.selected_id())]))
    }

    /// Make filter `id` (the default or a saved one) the active filter and
    /// list its problems. Nothing is written.
    ///
    /// # Errors
    ///
    /// - `Error::NotFound` if no filter has id `id`.
    /// - `Error::Db` if the filter or its problems cannot be loaded.
    ///
    /// On error nothing changes.
    pub fn activate_filter(&mut self, id: Id<Filter>) -> Result<()> {
        if id == self.filter.id {
            return Ok(());
        }
        let (filter, problems) = self.load_filter(id)?;
        self.show_filter(filter, problems);
        Ok(())
    }

    /// Filter `id` and its problems, read without changing anything.
    fn load_filter(&self, id: Id<Filter>) -> Result<(Filter, Vec<Problem>)> {
        let filter = db::filter::get(&self.conn, id)?;
        let problems = db::problem::load(&self.conn, &filter.selection)?;
        Ok((filter, problems))
    }

    /// Make `filter` the active one and list `problems`, its problems.
    fn show_filter(&mut self, filter: Filter, problems: Vec<Problem>) {
        let keep_id = self.selected_id();
        self.filter = filter;
        self.set_problems(problems, keep_id);
    }

    /// Save selection `s` as a new saved filter called `name` and return
    /// its id. The active filter does not change.
    ///
    /// # Errors
    ///
    /// - `Error::Duplicate` if a filter called `name` exists.
    /// - `Error::EmptyField` if `name` is empty.
    /// - `Error::InvalidLink` if a category or topic does not exist.
    /// - `Error::Db` for any other database failure.
    ///
    /// On error nothing changes.
    pub fn save_filter_as(&mut self, s: &Selection, name: &str) -> Result<Done<Id<Filter>>> {
        let id = db::filter::create(&mut self.conn, name, s)?;
        Ok(Done::new(id, [self.reload_saved()]))
    }

    /// Delete saved filter `id`. If it was active, the default becomes
    /// active again.
    ///
    /// # Errors
    ///
    /// - `Error::DefaultFilter` if `id` is the default filter.
    /// - `Error::NotFound` if no filter has id `id`.
    /// - `Error::LoadDefault` if it is active and the default filter or its
    ///   problems cannot be loaded (then it is not deleted).
    /// - `Error::Db` for any other database failure.
    ///
    /// On error nothing changes.
    pub fn delete_saved_filter(&mut self, id: Id<Filter>) -> Result<Done> {
        // Load what replaces it before deleting: the active filter must
        // never be one that no longer exists.
        let replacement = if self.filter.id == id && !self.filter.is_default {
            let default =
                self.load_filter(self.default_filter_id)
                    .map_err(|e| Error::LoadDefault {
                        source: Box::new(e),
                    })?;
            Some(default)
        } else {
            None
        };
        db::filter::delete(&self.conn, id)?;
        if let Some((filter, problems)) = replacement {
            self.show_filter(filter, problems);
        }
        Ok(Done::new((), [self.reload_saved()]))
    }

    /// Reload the list of saved filters (after one is created or deleted).
    /// On error nothing changes.
    fn reload_saved(&mut self) -> Result<()> {
        self.saved_filters = db::filter::load_saved(&self.conn)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, problem};
    use crate::db;
    use crate::db::testing::unknown;
    use crate::error::Error;
    use crate::model::{FilterStatus, Selection};

    #[test]
    fn cycle_status_is_stored() {
        let mut app = app();
        app.cycle_status().unwrap().fresh();
        let done = app.cycle_status().unwrap();
        assert!(done.stale.is_none());
        assert_eq!(app.filter.selection.status, FilterStatus::Solved);
        let stored = db::filter::get_default(&app.conn).unwrap();
        assert_eq!(stored.selection.status, FilterStatus::Solved);
    }

    #[test]
    fn failed_cycle_status_changes_nothing() {
        let mut app = app();
        let id = app
            .save_filter_as(&Selection::default(), "Gone")
            .unwrap()
            .value;
        app.activate_filter(id).unwrap();
        db::filter::delete(&app.conn, id).unwrap(); // gone behind the app's back

        let err = app.cycle_status().unwrap_err();
        assert!(matches!(err, Error::NotFound { .. }), "{err:?}");
        assert_eq!(app.filter.selection.status, FilterStatus::All);
        assert!(app.conn.is_autocommit());
    }

    #[test]
    fn apply_filter_filters_the_list() {
        let mut app = app();
        let topic = app.topics[0].id;
        let mut tagged = problem(&app, "Tagged");
        tagged.topic_ids.insert(topic);
        app.save_problem(None, &tagged).unwrap().fresh();
        app.save_problem(None, &problem(&app, "Plain"))
            .unwrap()
            .fresh();

        let mut edited = app.filter.selection.clone();
        edited.topic_ids.insert(topic);
        app.apply_filter(&edited).unwrap().fresh();

        assert_eq!(app.problems.len(), 1);
        assert_eq!(app.problems[0].fields.name, "Tagged");
        assert!(app.filter.is_default, "id, name and is_default are kept");
        let stored = db::filter::get_default(&app.conn).unwrap();
        assert_eq!(stored.selection, edited);
    }

    #[test]
    fn apply_unchanged_filter_writes_nothing() {
        let mut app = app();
        let before = app.conn.total_changes();
        app.apply_filter(&app.filter.selection.clone())
            .unwrap()
            .fresh();
        assert_eq!(app.conn.total_changes(), before);
    }

    #[test]
    fn apply_filter_with_unknown_topic_changes_nothing() {
        let mut app = app();
        let mut edited = app.filter.selection.clone();
        edited.topic_ids.insert(unknown());
        let err = app.apply_filter(&edited).unwrap_err();
        assert!(matches!(err, Error::InvalidLink { .. }), "{err:?}");
        assert!(!app.filter.selection.has_ticks());
        let stored = db::filter::get_default(&app.conn).unwrap();
        assert_eq!(stored.selection, app.filter.selection);
    }

    #[test]
    fn apply_filter_reports_a_failed_reload() {
        let mut app = app();
        app.save_problem(None, &problem(&app, "A")).unwrap().fresh();
        app.conn.execute_batch("DROP TABLE problem").unwrap();

        let done = app.cycle_status().unwrap();
        assert!(matches!(done.stale, Some(Error::Db(_))));
        // The write is kept; the list still shows the old problems.
        assert_eq!(app.filter.selection.status, FilterStatus::Unsolved);
        assert_eq!(app.problems.len(), 1);
    }

    #[test]
    fn activate_unknown_filter_changes_nothing() {
        let mut app = app();
        let err = app.activate_filter(unknown()).unwrap_err();
        assert!(matches!(err, Error::NotFound { .. }), "{err:?}");
        assert!(app.filter.is_default);
    }

    #[test]
    fn activate_keeps_old_filter_if_problems_cannot_load() {
        let mut app = app();
        let id = app
            .save_filter_as(&Selection::default(), "Mine")
            .unwrap()
            .value;
        app.conn.execute_batch("DROP TABLE problem").unwrap();
        assert!(matches!(app.activate_filter(id), Err(Error::Db(_))));
        assert!(app.filter.is_default);
    }

    #[test]
    fn saved_filters_lifecycle() {
        let mut app = app();
        let solved = Selection {
            status: FilterStatus::Solved,
            ..Selection::default()
        };
        let done = app.save_filter_as(&solved, "Done").unwrap();
        assert!(done.stale.is_none());
        assert_eq!(app.saved_filters[0].id, done.value);
        assert!(app.filter.is_default, "saving does not activate it");

        // Activate it, edit it: the default stays as it was.
        let id = done.value;
        app.activate_filter(id).unwrap();
        assert_eq!(app.filter.id, id);
        app.cycle_status().unwrap().fresh(); // solved -> all, stored on the saved filter
        let default = db::filter::get_default(&app.conn).unwrap();
        assert_eq!(default.selection.status, FilterStatus::All);

        // Deleting the active filter goes back to the default.
        let done = app.delete_saved_filter(id).unwrap();
        assert!(done.stale.is_none());
        assert_eq!(app.filter.id, app.default_filter_id);
        assert!(app.saved_filters.is_empty());
    }

    #[test]
    fn save_filter_as_rejects_used_or_empty_name() {
        let mut app = app();
        app.save_filter_as(&Selection::default(), "Done")
            .unwrap()
            .fresh();
        let used = app.save_filter_as(&Selection::default(), "Done");
        assert!(matches!(used, Err(Error::Duplicate { .. })), "{used:?}");
        let empty = app.save_filter_as(&Selection::default(), "");
        assert!(matches!(empty, Err(Error::EmptyField { .. })), "{empty:?}");
        assert_eq!(app.saved_filters.len(), 1);
        assert!(app.conn.is_autocommit());
    }

    #[test]
    fn default_filter_cannot_be_deleted() {
        let mut app = app();
        let result = app.delete_saved_filter(app.default_filter_id);
        assert!(matches!(result, Err(Error::DefaultFilter)), "{result:?}");
        assert!(app.filter.is_default);
    }

    #[test]
    fn deleting_active_filter_keeps_it_if_the_default_cannot_load() {
        let mut app = app();
        let id = app
            .save_filter_as(&Selection::default(), "Mine")
            .unwrap()
            .value;
        app.save_problem(None, &problem(&app, "A")).unwrap().fresh();
        app.activate_filter(id).unwrap();
        let (filter, problems) = (app.filter.clone(), app.problems.clone());
        app.conn.execute_batch("DROP TABLE problem").unwrap();

        let err = app.delete_saved_filter(id).unwrap_err();
        assert!(
            matches!(&err, Error::LoadDefault { source } if matches!(**source, Error::Db(_))),
            "{err:?}"
        );
        assert_eq!(app.filter, filter, "still active");
        assert_eq!(app.problems, problems);
        assert_eq!(app.saved_filters.len(), 1);
        assert!(db::filter::get(&app.conn, id).is_ok(), "not deleted");
        assert!(app.conn.is_autocommit());
    }

    #[test]
    fn deleting_active_filter_keeps_it_if_the_default_is_missing() {
        let mut app = app();
        let id = app
            .save_filter_as(&Selection::default(), "Mine")
            .unwrap()
            .value;
        app.activate_filter(id).unwrap();
        let filter = app.filter.clone();
        app.default_filter_id = unknown();

        // Not a bare `NotFound`: that would be about the filter to delete.
        let err = app.delete_saved_filter(id).unwrap_err();
        assert!(
            matches!(&err, Error::LoadDefault { source }
                if matches!(**source, Error::NotFound { .. })),
            "{err:?}"
        );
        assert_eq!(app.filter, filter, "still active");
        assert_eq!(app.saved_filters.len(), 1);
        assert!(db::filter::get(&app.conn, id).is_ok(), "not deleted");
        assert!(app.conn.is_autocommit());
    }

    #[test]
    fn deleting_an_inactive_filter_keeps_the_active_one() {
        let mut app = app();
        let id = app
            .save_filter_as(&Selection::default(), "Mine")
            .unwrap()
            .value;
        app.cycle_status().unwrap().fresh(); // the default is active, edited
        let active = app.filter.clone();

        app.delete_saved_filter(id).unwrap().fresh();
        assert_eq!(app.filter, active);
        assert!(app.saved_filters.is_empty());
    }
}
