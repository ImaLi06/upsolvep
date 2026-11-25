//! Actions on problems (and on contests, created from the problem form).

use super::{App, Done};
use crate::db;
use crate::error::Result;
use crate::model::{Contest, ContestFields, Id, Problem, ProblemFields};

/// A problem that was saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Saved {
    /// The saved problem.
    pub id: Id<Problem>,
    /// The active filter does not list it (e.g. marked solved while showing
    /// unsolved only). False if the list could not be reloaded.
    pub hidden: bool,
}

impl App {
    /// Mark the selected problem solved / unsolved. With a status filter it
    /// may leave the list: then the cursor keeps its row. Does nothing if
    /// the list is empty.
    ///
    /// # Errors
    ///
    /// - `Error::NotFound` if the problem no longer exists.
    /// - `Error::Db` for any other database failure.
    ///
    /// On error nothing changes.
    pub fn toggle_solved(&mut self) -> Result<Done> {
        let Some(p) = self.selected() else {
            return Ok(Done::new((), []));
        };
        let (id, solved) = (p.id, p.fields.solved);
        db::problem::set_solved(&self.conn, id, !solved)?;
        Ok(Done::new((), [self.reload(Some(id))]))
    }

    /// Delete the selected problem; the cursor moves to the next one. Its
    /// notes stay, without the link. Does nothing if the list is empty.
    ///
    /// # Errors
    ///
    /// - `Error::NotFound` if the problem no longer exists.
    /// - `Error::Db` for any other database failure.
    ///
    /// On error nothing changes.
    pub fn delete_selected(&mut self) -> Result<Done> {
        let Some(id) = self.selected_id() else {
            return Ok(Done::new((), []));
        };
        db::problem::delete(&self.conn, id)?;
        Ok(Done::new(
            (),
            [
                self.reload(None),                          // same row: now the next problem
                self.reload_notes(self.selected_note_id()), // its links are gone
            ],
        ))
    }

    /// Store `fields`: as a new problem if `id` is `None`, otherwise over
    /// problem `id`. Then the list is reloaded with the cursor on it.
    ///
    /// # Errors
    ///
    /// - `Error::NotFound` if `id` is given and no problem has it.
    /// - `Error::EmptyField` if the name is empty.
    /// - `Error::InvalidLink` if the platform, contest or a topic does not
    ///   exist.
    /// - `Error::Db` for any other database failure.
    ///
    /// On error nothing changes.
    pub fn save_problem(
        &mut self,
        id: Option<Id<Problem>>,
        fields: &ProblemFields,
    ) -> Result<Done<Saved>> {
        let id = match id {
            None => db::problem::create(&mut self.conn, fields)?,
            Some(id) => {
                let p = Problem {
                    id,
                    fields: fields.clone(),
                };
                db::problem::update(&mut self.conn, &p)?;
                id
            }
        };
        let listed = self.reload(Some(id));
        // Only a fresh list can tell whether the filter hides it.
        let hidden = listed.is_ok() && !self.problems.iter().any(|p| p.id == id);
        let named = self.reload_notes(self.selected_note_id()); // a new or renamed problem
        Ok(Done::new(Saved { id, hidden }, [listed, named]))
    }

    /// Create a contest with fields `c`, reload the contest list and return
    /// its id.
    ///
    /// # Errors
    ///
    /// - `Error::Duplicate` if a contest with that name and year exists.
    /// - `Error::EmptyField` if the name is empty.
    /// - `Error::Invalid` if the year is not positive.
    /// - `Error::Db` for any other database failure.
    ///
    /// On error nothing changes.
    pub fn create_contest(&mut self, c: &ContestFields) -> Result<Done<Id<Contest>>> {
        let id = db::contest::create(&self.conn, c)?;
        Ok(Done::new(id, [self.reload_contests()]))
    }

    /// Reload the contest list. On error nothing changes.
    fn reload_contests(&mut self) -> Result<()> {
        self.contests = db::contest::load(&self.conn)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, problem};
    use crate::db::testing::unknown;
    use crate::error::Error;
    use crate::model::{ContestFields, FilterStatus, find};

    fn contest(name: &str, year: i32) -> ContestFields {
        ContestFields {
            name: name.into(),
            year,
            url: None,
        }
    }

    #[test]
    fn save_new_then_edit() {
        let mut app = app();
        app.save_problem(None, &problem(&app, "B")).unwrap().fresh();
        let saved = app.save_problem(None, &problem(&app, "A")).unwrap().fresh();
        assert!(!saved.hidden);

        // The cursor follows the saved problem.
        let a = app.selected().unwrap().clone();
        assert_eq!((a.id, a.fields.name.as_str()), (saved.id, "A"));

        let mut edited = a.fields.clone();
        edited.name = "C".into();
        app.save_problem(Some(a.id), &edited).unwrap().fresh();
        assert_eq!(app.selected().unwrap().id, a.id); // moved to the end, cursor too
        assert_eq!(app.cursor, 1);
    }

    #[test]
    fn invalid_problem_changes_nothing() {
        let mut app = app();
        let empty = app.save_problem(None, &problem(&app, ""));
        assert!(matches!(empty, Err(Error::EmptyField { .. })), "{empty:?}");

        let mut unknown_topic = problem(&app, "A");
        unknown_topic.topic_ids.insert(unknown());
        let bad_link = app.save_problem(None, &unknown_topic);
        assert!(
            matches!(bad_link, Err(Error::InvalidLink { .. })),
            "{bad_link:?}"
        );
        assert!(app.problems.is_empty());
        assert!(app.conn.is_autocommit(), "no transaction left open");
    }

    #[test]
    fn update_of_a_missing_problem_changes_nothing() {
        let mut app = app();
        let result = app.save_problem(Some(unknown()), &problem(&app, "Ghost"));
        assert!(matches!(result, Err(Error::NotFound { .. })), "{result:?}");
        assert!(app.problems.is_empty());
        assert!(app.conn.is_autocommit(), "no transaction left open");
    }

    #[test]
    fn saved_but_hidden_by_filter() {
        let mut app = app();
        app.cycle_status().unwrap().fresh(); // unsolved only
        let mut p = problem(&app, "Done");
        p.solved = true;
        let saved = app.save_problem(None, &p).unwrap().fresh();
        assert!(saved.hidden);
        assert!(app.problems.is_empty());
    }

    #[test]
    fn failed_notes_reload_after_save_is_reported() {
        let mut app = app();
        app.cycle_status().unwrap().fresh(); // unsolved only
        let mut p = problem(&app, "Done");
        p.solved = true;
        // The problem is stored and the list reloads; the notes cannot.
        app.conn.execute_batch("DROP TABLE note").unwrap();
        let done = app.save_problem(None, &p).unwrap();
        assert!(matches!(done.stale, Some(Error::Db(_))), "{:?}", done.stale);
        assert!(done.value.hidden, "the problem list was fresh");
    }

    #[test]
    fn failed_list_reload_after_create_is_not_hidden() {
        let mut app = app();
        // The first save caches the topic insert. B has no topics, so its
        // create takes the insert from the cache and never runs it: it works
        // without the table. The reload loads each problem's topics and fails.
        app.save_problem(None, &problem(&app, "A")).unwrap().fresh();
        app.conn.execute_batch("DROP TABLE problem_topic").unwrap();
        let done = app.save_problem(None, &problem(&app, "B")).unwrap();
        assert!(matches!(done.stale, Some(Error::Db(_))), "{:?}", done.stale);
        assert!(!done.value.hidden, "an old list cannot tell");
        assert_eq!(app.problems.len(), 1, "the old list stays");
    }

    #[test]
    fn toggle_solved_with_status_filter() {
        let mut app = app();
        for name in ["A", "B", "C"] {
            app.save_problem(None, &problem(&app, name))
                .unwrap()
                .fresh();
        }
        app.cycle_status().unwrap().fresh(); // unsolved only
        assert_eq!(app.filter.selection.status, FilterStatus::Unsolved);
        app.cursor = 1; // B

        app.toggle_solved().unwrap().fresh(); // B leaves the list; the cursor keeps its row
        let names: Vec<_> = app
            .problems
            .iter()
            .map(|p| p.fields.name.as_str())
            .collect();
        assert_eq!(names, ["A", "C"]);
        assert_eq!(app.selected().unwrap().fields.name, "C");
    }

    #[test]
    fn toggle_or_delete_of_a_missing_problem_changes_nothing() {
        let mut app = app();
        app.save_problem(None, &problem(&app, "A")).unwrap().fresh();
        let listed = app.problems.clone();
        crate::db::problem::delete(&app.conn, listed[0].id).unwrap(); // behind its back

        let toggled = app.toggle_solved();
        assert!(
            matches!(toggled, Err(Error::NotFound { .. })),
            "{toggled:?}"
        );
        let deleted = app.delete_selected();
        assert!(
            matches!(deleted, Err(Error::NotFound { .. })),
            "{deleted:?}"
        );
        assert_eq!(app.problems, listed);
    }

    #[test]
    fn delete_moves_to_next() {
        let mut app = app();
        for name in ["A", "B", "C"] {
            app.save_problem(None, &problem(&app, name))
                .unwrap()
                .fresh();
        }
        app.cursor = 1;
        app.delete_selected().unwrap().fresh();
        assert_eq!(app.selected().unwrap().fields.name, "C");
        app.delete_selected().unwrap().fresh(); // last row: cursor moves up
        assert_eq!(app.selected().unwrap().fields.name, "A");
        app.delete_selected().unwrap().fresh();
        assert!(app.selected().is_none());
        app.delete_selected().unwrap().fresh(); // empty list: nothing happens
    }

    #[test]
    fn create_contest_reloads_list() {
        let mut app = app();
        let c = contest("ICPC", 2024);
        let id = app.create_contest(&c).unwrap().fresh();
        assert!(find(&app.contests, id).is_some());

        let again = app.create_contest(&c); // same name and year
        assert!(matches!(again, Err(Error::Duplicate { .. })), "{again:?}");
        assert_eq!(app.contests.len(), 1);
    }

    #[test]
    fn invalid_contest_changes_nothing() {
        let mut app = app();
        let empty = app.create_contest(&contest("", 2024));
        assert!(matches!(empty, Err(Error::EmptyField { .. })), "{empty:?}");
        let bad_year = app.create_contest(&contest("ICPC", 0));
        assert!(
            matches!(bad_year, Err(Error::Invalid { .. })),
            "{bad_year:?}"
        );
        assert!(app.contests.is_empty());
    }
}
