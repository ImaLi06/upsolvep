//! Actions on notes.

use super::{App, Done, cursor_after_reload};
use crate::db;
use crate::error::Result;
use crate::model::{Id, Note, NoteFields, Problem};

impl App {
    /// The selected note, or `None` if there are no notes.
    pub fn selected_note(&self) -> Option<&Note> {
        self.notes.get(self.note_cursor)
    }

    /// The notes linked to problem `problem_id`, most recently edited first.
    pub fn notes_of(&self, problem_id: Id<Problem>) -> Vec<&Note> {
        self.notes
            .iter()
            .filter(|n| n.fields.problem_ids.contains(problem_id))
            .collect()
    }

    /// Move the note cursor by `delta` rows, clamped to the list.
    pub fn move_note_cursor(&mut self, delta: isize) {
        let Some(last) = self.notes.len().checked_sub(1) else {
            return; // no notes
        };
        self.note_cursor = self.note_cursor.saturating_add_signed(delta).min(last);
    }

    /// Delete the selected note; the cursor moves to the next one. The
    /// linked problems and topics are not touched. Does nothing if there are
    /// no notes.
    ///
    /// # Errors
    ///
    /// - `Error::NotFound` if the note no longer exists.
    /// - `Error::Db` for any other database failure.
    ///
    /// On error nothing changes.
    pub fn delete_selected_note(&mut self) -> Result<Done> {
        let Some(id) = self.selected_note_id() else {
            return Ok(Done::new((), []));
        };
        db::note::delete(&self.conn, id)?;
        Ok(Done::new((), [self.reload_notes(None)])) // same row: now the next note
    }

    /// Store `fields`: as a new note if `id` is `None`, otherwise over note
    /// `id` (the timestamps are set by the database), and return its id.
    /// Then the notes are reloaded with the cursor on it: a saved note is
    /// the most recent, so it goes first.
    ///
    /// # Errors
    ///
    /// - `Error::NotFound` if `id` is given and no note has it.
    /// - `Error::EmptyField` if the title is empty.
    /// - `Error::InvalidLink` if a linked topic or problem does not exist.
    /// - `Error::Db` for any other database failure.
    ///
    /// On error nothing changes.
    pub fn save_note(
        &mut self,
        id: Option<Id<Note>>,
        fields: &NoteFields,
    ) -> Result<Done<Id<Note>>> {
        let id = match id {
            None => db::note::create(&mut self.conn, fields)?,
            Some(id) => {
                db::note::update(&mut self.conn, id, fields)?;
                id
            }
        };
        Ok(Done::new(id, [self.reload_notes(Some(id))]))
    }

    /// Id of the selected note, to keep the cursor on it after a reload.
    pub(super) fn selected_note_id(&self) -> Option<Id<Note>> {
        self.selected_note().map(|n| n.id)
    }

    /// Reload the notes and the problem names (after a change to notes or
    /// problems). The cursor goes to note `keep_id` if it exists; otherwise
    /// it keeps its row, clamped to the new length. On error nothing changes.
    pub(super) fn reload_notes(&mut self, keep_id: Option<Id<Note>>) -> Result<()> {
        let notes = db::note::load(&self.conn)?;
        let names = db::problem::load_names(&self.conn)?;
        let kept = keep_id.and_then(|id| notes.iter().position(|n| n.id == id));
        self.note_cursor = cursor_after_reload(kept, self.note_cursor, notes.len());
        (self.notes, self.problem_names) = (notes, names);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, problem};
    use crate::db::testing::unknown;
    use crate::error::Error;
    use crate::model::NoteFields;

    fn note(title: &str) -> NoteFields {
        NoteFields {
            title: title.into(),
            ..NoteFields::default()
        }
    }

    #[test]
    fn starts_with_stored_notes() {
        let app = app();
        assert!(app.notes.is_empty() && app.selected_note().is_none());
    }

    #[test]
    fn cursor_moves_and_is_clamped() {
        let mut app = app();
        app.move_note_cursor(1); // no notes: nothing happens
        assert_eq!(app.note_cursor, 0);

        for title in ["A", "B", "C"] {
            app.save_note(None, &note(title)).unwrap().fresh();
        }
        // Same second: newest id first.
        let titles: Vec<_> = app.notes.iter().map(|n| n.fields.title.as_str()).collect();
        assert_eq!(titles, ["C", "B", "A"]);

        app.move_note_cursor(10);
        assert_eq!(app.selected_note().unwrap().fields.title, "A");
        app.move_note_cursor(-1);
        assert_eq!(app.selected_note().unwrap().fields.title, "B");
        app.move_note_cursor(-10);
        assert_eq!(app.note_cursor, 0);
    }

    #[test]
    fn delete_moves_to_next() {
        let mut app = app();
        for title in ["A", "B", "C"] {
            app.save_note(None, &note(title)).unwrap().fresh(); // listed C, B, A
        }
        app.note_cursor = 1;
        app.delete_selected_note().unwrap().fresh();
        assert_eq!(app.selected_note().unwrap().fields.title, "A");
        app.delete_selected_note().unwrap().fresh(); // last row: cursor moves up
        assert_eq!(app.selected_note().unwrap().fields.title, "C");
        app.delete_selected_note().unwrap().fresh();
        assert!(app.selected_note().is_none());
        app.delete_selected_note().unwrap().fresh(); // no notes: nothing happens
        assert!(app.notes.is_empty());
    }

    #[test]
    fn save_new_then_edit() {
        let mut app = app();
        app.save_note(None, &note("A")).unwrap().fresh();
        app.save_note(None, &note("B")).unwrap().fresh();
        assert_eq!(app.selected_note().unwrap().fields.title, "B"); // cursor follows it

        // Edit A: the cursor follows it. (It also becomes the most recent,
        // but a test runs within one second: timestamps tie.)
        let mut a = app.notes[1].clone();
        a.fields.title = "A2".into();
        a.fields.body = "text".into();
        app.save_note(Some(a.id), &a.fields).unwrap().fresh();
        let got = app.selected_note().unwrap();
        assert_eq!(
            (got.id, got.fields.title.as_str(), got.fields.body.as_str()),
            (a.id, "A2", "text")
        );
        assert_eq!(app.notes.len(), 2);
    }

    #[test]
    fn invalid_note_changes_nothing() {
        let mut app = app();
        let empty = app.save_note(None, &note(""));
        assert!(matches!(empty, Err(Error::EmptyField { .. })), "{empty:?}");

        let mut unknown_problem = note("Linked");
        unknown_problem.problem_ids.insert(unknown());
        let bad_link = app.save_note(None, &unknown_problem);
        assert!(
            matches!(bad_link, Err(Error::InvalidLink { .. })),
            "{bad_link:?}"
        );

        let gone = app.save_note(Some(unknown()), &note("Gone"));
        assert!(matches!(gone, Err(Error::NotFound { .. })), "{gone:?}");
        assert!(app.notes.is_empty());
        assert!(app.conn.is_autocommit(), "no transaction left open");
    }

    #[test]
    fn invalid_edit_keeps_the_note() {
        let mut app = app();
        app.save_note(None, &note("Kept")).unwrap().fresh();
        let stored = app.notes.clone();
        let id = stored[0].id;

        let mut empty_title = stored[0].fields.clone();
        empty_title.title = String::new();
        let mut unknown_problem = stored[0].fields.clone();
        unknown_problem.problem_ids.insert(unknown());
        let empty = app.save_note(Some(id), &empty_title);
        assert!(matches!(empty, Err(Error::EmptyField { .. })), "{empty:?}");
        assert_eq!(app.notes, stored, "the note is as it was");
        let bad_link = app.save_note(Some(id), &unknown_problem);
        assert!(
            matches!(bad_link, Err(Error::InvalidLink { .. })),
            "{bad_link:?}"
        );
        assert_eq!(app.notes, stored, "the note is as it was");
    }

    #[test]
    fn delete_of_a_missing_note_changes_nothing() {
        let mut app = app();
        app.save_note(None, &note("A")).unwrap().fresh();
        let listed = app.notes.clone();
        crate::db::note::delete(&app.conn, listed[0].id).unwrap(); // behind its back
        let result = app.delete_selected_note();
        assert!(matches!(result, Err(Error::NotFound { .. })), "{result:?}");
        assert_eq!(app.notes, listed);
    }

    #[test]
    fn notes_of_a_problem() {
        let mut app = app();
        app.save_problem(None, &problem(&app, "A")).unwrap().fresh();
        let a = app.selected().unwrap().id;
        app.save_problem(None, &problem(&app, "B")).unwrap().fresh();
        let b = app.selected().unwrap().id;
        for (title, ids) in [("Only A", vec![a]), ("Both", vec![a, b]), ("None", vec![])] {
            let mut n = note(title);
            n.problem_ids = ids.into_iter().collect();
            app.save_note(None, &n).unwrap().fresh();
        }
        let titles = |id| -> Vec<String> {
            app.notes_of(id)
                .iter()
                .map(|n| n.fields.title.clone())
                .collect()
        };
        assert_eq!(titles(a), ["Both", "Only A"]); // newest first
        assert_eq!(titles(b), ["Both"]);
        assert!(titles(unknown()).is_empty());
    }

    #[test]
    fn problem_changes_reach_the_notes() {
        let mut app = app();
        app.save_problem(None, &problem(&app, "Two Sum"))
            .unwrap()
            .fresh();
        let p = app.selected().unwrap().clone();
        let mut n = note("Hashing");
        n.problem_ids = [p.id].into_iter().collect();
        app.save_note(None, &n).unwrap().fresh();
        assert_eq!(app.problem_names[&p.id], "Two Sum");

        // Renamed: the note shows the new name.
        let mut renamed = p.fields.clone();
        renamed.name = "2Sum".into();
        app.save_problem(Some(p.id), &renamed).unwrap().fresh();
        assert_eq!(app.problem_names[&p.id], "2Sum");

        // Deleted: the note stays, without the link.
        app.delete_selected().unwrap().fresh();
        assert_eq!(app.notes.len(), 1);
        assert!(app.notes[0].fields.problem_ids.is_empty());
        assert!(!app.problem_names.contains_key(&p.id));
    }

    #[test]
    fn failed_reload_returns_error_and_keeps_old_lists() {
        let mut app = app();
        app.save_problem(None, &problem(&app, "A")).unwrap().fresh();
        for title in ["A", "B"] {
            app.save_note(None, &note(title)).unwrap().fresh();
        }
        app.note_cursor = 1;
        let (notes, names) = (app.notes.clone(), app.problem_names.clone());
        // Notes load, names do not: neither list may change.
        app.conn.execute_batch("DROP TABLE problem").unwrap();
        assert!(matches!(app.reload_notes(None), Err(Error::Db(_))));
        assert_eq!((app.notes, app.problem_names), (notes, names));
        assert_eq!(app.note_cursor, 1);
    }
}
