//! Actions on the active filter and on saved filters.

use super::App;
use crate::db;
use crate::error::Error;
use crate::model::{Filter, Id};

impl App {
    /// Status of the active filter: all -> unsolved -> solved -> all.
    pub fn cycle_status(&mut self) {
        let old = self.filter.status;
        self.filter.status = old.next();
        if let Err(e) = db::filter::update(&mut self.conn, &self.filter) {
            self.filter.status = old;
            return self.report("Cannot save the filter", &e);
        }
        self.reload(self.selected_id());
    }

    /// Store the status and selections of `edited` in the active filter
    /// (the filter popup edits a copy and calls this when it closes).
    /// Nothing is written if they did not change.
    pub fn apply_filter(&mut self, edited: &Filter) {
        if self.filter.same_selection(edited) {
            return;
        }
        // Build the new version aside and replace the active filter only
        // once it is stored, so a failed write leaves everything as it was.
        let next = Filter {
            status: edited.status,
            category_ids: edited.category_ids.clone(),
            topic_ids: edited.topic_ids.clone(),
            ..self.filter.clone() // id, name, is_default
        };
        if let Err(e) = db::filter::update(&mut self.conn, &next) {
            return self.report("Cannot save the filter", &e);
        }
        self.filter = next;
        self.reload(self.selected_id());
    }

    /// Make filter `id` (the default or a saved one) the active filter.
    pub fn activate_filter(&mut self, id: Id<Filter>) {
        if id == self.filter.id {
            return;
        }
        match db::filter::get(&self.conn, id) {
            Ok(f) => self.filter = f,
            Err(e) => return self.report("Cannot load the filter", &e),
        }
        self.reload(self.selected_id());
    }

    /// Save `f`'s status and selections as a new saved filter called
    /// `name`. The active filter does not change. Returns true on success;
    /// on error (e.g. empty or repeated name) sets the message.
    pub fn save_filter_as(&mut self, f: &Filter, name: &str) -> bool {
        match db::filter::save_as(&mut self.conn, f, name) {
            Ok(_) => {
                self.reload_saved();
                true
            }
            Err(Error::EmptyField { .. } | Error::Duplicate { .. }) => {
                // Empty name, or one that is already used (UNIQUE).
                self.message = "The name is empty or already used".into();
                false
            }
            Err(e) => {
                self.report("Cannot save the filter", &e);
                false
            }
        }
    }

    /// Delete saved filter `id`. If it was active, the default becomes
    /// active again.
    pub fn delete_saved_filter(&mut self, id: Id<Filter>) {
        if let Err(e) = db::filter::delete(&self.conn, id) {
            // Error::DefaultFilter displays "the default filter cannot be
            // deleted".
            return self.report("Cannot delete the filter", &e);
        }
        if self.filter.id == id {
            self.activate_filter(self.default_filter_id);
        }
        self.reload_saved();
    }

    /// Reload the list of saved filters (after one is created or deleted).
    fn reload_saved(&mut self) {
        match db::filter::load_saved(&self.conn) {
            Ok(fresh) => self.saved_filters = fresh,
            Err(e) => self.report("Cannot load saved filters", &e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, problem};
    use crate::db;
    use crate::model::{Filter, FilterStatus};

    #[test]
    fn cycle_status_is_stored() {
        let mut app = app();
        app.cycle_status();
        app.cycle_status();
        assert_eq!(app.filter.status, FilterStatus::Solved);
        let stored = db::filter::get_default(&app.conn).unwrap();
        assert_eq!(stored.status, FilterStatus::Solved);
    }

    #[test]
    fn apply_filter_filters_the_list() {
        let mut app = app();
        let topic = app.topics[0].id;
        let mut tagged = problem(&app, "Tagged");
        tagged.topic_ids.insert(topic);
        assert!(app.save_problem(None, &tagged));
        assert!(app.save_problem(None, &problem(&app, "Plain")));

        let mut edited = app.filter.clone();
        edited.topic_ids.insert(topic);
        app.apply_filter(&edited);

        assert_eq!(app.problems.len(), 1);
        assert_eq!(app.problems[0].fields.name, "Tagged");
        assert!(app.filter.is_default, "id, name and is_default are kept");
        let stored = db::filter::get_default(&app.conn).unwrap();
        assert!(stored.same_selection(&edited));
    }

    #[test]
    fn apply_unchanged_filter_writes_nothing() {
        let mut app = app();
        let before = app.conn.total_changes();
        app.apply_filter(&app.filter.clone());
        assert_eq!(app.conn.total_changes(), before);
    }

    #[test]
    fn saved_filters_lifecycle() {
        let mut app = app();
        let solved = Filter {
            status: FilterStatus::Solved,
            ..Filter::default()
        };
        assert!(app.save_filter_as(&solved, "Done"));
        assert!(!app.save_filter_as(&solved, "Done")); // name taken
        assert_eq!(app.message, "The name is empty or already used");
        assert_eq!(app.saved_filters.len(), 1);
        app.message.clear();
        assert!(!app.save_filter_as(&solved, "")); // empty name
        assert_eq!(app.message, "The name is empty or already used");
        assert_eq!(app.saved_filters.len(), 1);
        assert!(app.filter.is_default, "saving does not activate it");

        // Activate it, edit it: the default stays as it was.
        let id = app.saved_filters[0].id;
        app.activate_filter(id);
        assert_eq!(app.filter.id, id);
        app.cycle_status(); // solved -> all, stored on the saved filter
        let default = db::filter::get_default(&app.conn).unwrap();
        assert_eq!(default.status, FilterStatus::All);

        // Deleting the active filter goes back to the default.
        app.delete_saved_filter(id);
        assert_eq!(app.filter.id, app.default_filter_id);
        assert!(app.saved_filters.is_empty());
    }

    #[test]
    fn default_filter_cannot_be_deleted() {
        let mut app = app();
        app.delete_saved_filter(app.default_filter_id);
        assert_eq!(
            app.message,
            "Cannot delete the filter: the default filter cannot be deleted"
        );
    }
}
