//! Actions on problems (and on contests, created from the problem form).

use super::App;
use crate::db;
use crate::error::Error;
use crate::model::{Contest, ContestFields, Id, Problem, ProblemFields};

impl App {
    /// Mark the selected problem solved / unsolved.
    pub fn toggle_solved(&mut self) {
        let Some(p) = self.selected() else { return };
        let (id, solved) = (p.id, p.fields.solved);
        if let Err(e) = db::problem::set_solved(&self.conn, id, !solved) {
            return self.report("Cannot update the problem", &e);
        }
        // With a status filter the problem may leave the list: then the
        // cursor keeps its row.
        self.reload_or_report(Some(id));
    }

    /// Delete the selected problem; the cursor moves to the next one.
    pub fn delete_selected(&mut self) {
        let Some(id) = self.selected_id() else { return };
        if let Err(e) = db::problem::delete(&self.conn, id) {
            return self.report("Cannot delete the problem", &e);
        }
        self.reload_or_report(None); // same row: now the next problem
        self.reload_notes_or_report(self.selected_note_id()); // its links to notes are gone
    }

    /// Store `fields`: as a new problem if `id` is `None`, otherwise over
    /// problem `id`. Then the list is reloaded with the cursor on it.
    /// Returns true on success; on error sets the message and returns false
    /// (nothing changes).
    pub fn save_problem(&mut self, id: Option<Id<Problem>>, fields: &ProblemFields) -> bool {
        let result = match id {
            None => db::problem::create(&mut self.conn, fields),
            Some(id) => {
                let p = Problem {
                    id,
                    fields: fields.clone(),
                };
                db::problem::update(&mut self.conn, &p).map(|()| id)
            }
        };
        let id = match result {
            Ok(id) => id,
            Err(Error::EmptyField { .. } | Error::InvalidLink { .. } | Error::Invalid { .. }) => {
                // The schema rejected a field: empty name, missing platform...
                self.message = "Cannot save: the name is empty or a field is invalid".into();
                return false;
            }
            Err(e) => {
                self.report("Cannot save the problem", &e);
                return false;
            }
        };

        self.reload_or_report(Some(id));
        self.reload_notes_or_report(self.selected_note_id()); // a new or renamed problem
        if !self.problems.iter().any(|p| p.id == id) {
            // e.g. marked solved while showing unsolved only
            self.message = "Saved, but the active filter hides it".into();
        }
        true
    }

    /// Create a contest with fields `c` and reload the contest list.
    /// Returns its id, or `None` on error with the message set: "That
    /// contest already exists" for a used name and year, the error itself
    /// for anything else (empty name, year <= 0).
    pub fn create_contest(&mut self, c: &ContestFields) -> Option<Id<Contest>> {
        let id = match db::contest::create(&self.conn, c) {
            Ok(id) => id,
            Err(Error::Duplicate { .. }) => {
                // UNIQUE (name, year): the form already checks name and year.
                self.message = "That contest already exists".into();
                return None;
            }
            Err(e) => {
                self.report("Cannot create the contest", &e);
                return None;
            }
        };
        match db::contest::load(&self.conn) {
            Ok(fresh) => self.contests = fresh,
            // It was created; only the list could not be refreshed.
            Err(e) => self.report("Cannot load contests", &e),
        }
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, problem};
    use crate::db::testing::unknown;
    use crate::model::{FilterStatus, find};

    #[test]
    fn save_new_then_edit() {
        let mut app = app();
        assert!(app.save_problem(None, &problem(&app, "B")));
        assert!(app.save_problem(None, &problem(&app, "A")));

        // The cursor follows the saved problem.
        let a = app.selected().unwrap().clone();
        assert_eq!(a.fields.name, "A");

        let mut edited = a.fields.clone();
        edited.name = "C".into();
        assert!(app.save_problem(Some(a.id), &edited));
        assert_eq!(app.selected().unwrap().id, a.id); // moved to the end, cursor too
        assert_eq!(app.cursor, 1);
        assert!(app.message.is_empty());
    }

    #[test]
    fn invalid_problem_sets_message() {
        let mut app = app();
        assert!(!app.save_problem(None, &problem(&app, "")));
        assert!(app.message.contains("name is empty"));
        assert!(app.problems.is_empty());

        let mut unknown_topic = problem(&app, "A");
        unknown_topic.topic_ids.insert(unknown());
        assert!(!app.save_problem(None, &unknown_topic));
        assert!(app.message.contains("a field is invalid"));
        assert!(app.problems.is_empty());
    }

    #[test]
    fn update_of_a_missing_problem_changes_nothing() {
        let mut app = app();
        assert!(!app.save_problem(Some(unknown()), &problem(&app, "Ghost")));
        assert_eq!(
            app.message,
            "Cannot save the problem: the problem no longer exists"
        );
        assert!(app.problems.is_empty());
        assert!(app.conn.is_autocommit(), "no transaction left open");
    }

    #[test]
    fn saved_but_hidden_by_filter() {
        let mut app = app();
        app.cycle_status().unwrap().fresh(); // unsolved only
        let mut p = problem(&app, "Done");
        p.solved = true;
        assert!(app.save_problem(None, &p));
        assert!(app.message.contains("hides it"));
    }

    #[test]
    fn toggle_solved_with_status_filter() {
        let mut app = app();
        for name in ["A", "B", "C"] {
            assert!(app.save_problem(None, &problem(&app, name)));
        }
        app.cycle_status().unwrap().fresh(); // unsolved only
        assert_eq!(app.filter.selection.status, FilterStatus::Unsolved);
        app.cursor = 1; // B

        app.toggle_solved(); // B leaves the list; the cursor keeps its row
        let names: Vec<_> = app
            .problems
            .iter()
            .map(|p| p.fields.name.as_str())
            .collect();
        assert_eq!(names, ["A", "C"]);
        assert_eq!(app.selected().unwrap().fields.name, "C");
    }

    #[test]
    fn delete_moves_to_next() {
        let mut app = app();
        for name in ["A", "B", "C"] {
            assert!(app.save_problem(None, &problem(&app, name)));
        }
        app.cursor = 1;
        app.delete_selected();
        assert_eq!(app.selected().unwrap().fields.name, "C");
        app.delete_selected(); // last row: cursor moves up
        assert_eq!(app.selected().unwrap().fields.name, "A");
        app.delete_selected();
        assert!(app.selected().is_none());
        app.delete_selected(); // empty list: nothing happens
        assert!(app.message.is_empty());
    }

    #[test]
    fn create_contest_reloads_list() {
        let mut app = app();
        let c = crate::model::ContestFields {
            name: "ICPC".into(),
            year: 2024,
            url: None,
        };
        let id = app.create_contest(&c).unwrap();
        assert!(find(&app.contests, id).is_some());

        assert_eq!(app.create_contest(&c), None); // same name and year
        assert_eq!(app.message, "That contest already exists");
    }

    #[test]
    fn create_contest_with_empty_name_says_so() {
        let mut app = app();
        let c = crate::model::ContestFields {
            name: String::new(),
            year: 2024,
            url: None,
        };
        assert_eq!(app.create_contest(&c), None);
        assert_eq!(
            app.message,
            "Cannot create the contest: the contest name is empty"
        );
        assert!(app.contests.is_empty());
    }

    #[test]
    fn create_contest_with_bad_year_says_so() {
        let mut app = app();
        let c = crate::model::ContestFields {
            name: "ICPC".into(),
            year: 0,
            url: None,
        };
        assert_eq!(app.create_contest(&c), None);
        assert_eq!(
            app.message,
            "Cannot create the contest: the contest has an invalid value"
        );
        assert!(app.contests.is_empty());
    }
}
