//! Actions on notes.

use super::App;
use crate::db;
use crate::model::Note;

impl App {
    /// The selected note, or `None` if there are no notes.
    pub fn selected_note(&self) -> Option<&Note> {
        self.notes.get(self.note_cursor)
    }

    /// Move the note cursor by `delta` rows, clamped to the list.
    pub fn move_note_cursor(&mut self, delta: isize) {
        let Some(last) = self.notes.len().checked_sub(1) else {
            return; // no notes
        };
        self.note_cursor = self.note_cursor.saturating_add_signed(delta).min(last);
    }

    /// Delete the selected note; the cursor moves to the next one. The
    /// linked problems and topics are not touched.
    pub fn delete_selected_note(&mut self) {
        let Some(id) = self.selected_note().map(|n| n.id) else {
            return;
        };
        if let Err(e) = db::note::delete(&self.conn, id) {
            return self.report("Cannot delete the note", &e);
        }
        self.reload_notes(); // same row: now the next note
    }

    /// Reload the notes and the problem names (after a change to notes or
    /// problems). The cursor stays on the selected note if it still exists;
    /// otherwise it keeps its row, clamped to the new length. On error the
    /// old lists are kept and the message is set.
    pub(super) fn reload_notes(&mut self) {
        let keep_id = self.selected_note().map(|n| n.id);
        let fresh = db::note::load(&self.conn)
            .and_then(|notes| Ok((notes, db::problem::names(&self.conn)?)));
        match fresh {
            Ok((notes, names)) => (self.notes, self.problem_names) = (notes, names),
            Err(e) => return self.report("Cannot load notes", &e),
        }
        let kept = keep_id.and_then(|id| self.notes.iter().position(|n| n.id == id));
        self.note_cursor = match kept {
            Some(row) => row,
            None => self.note_cursor.min(self.notes.len().saturating_sub(1)),
        };
    }

    /// Store a new note and reload, as the editor will (step N3). For the
    /// tests of other modules, which cannot reach the database.
    #[cfg(test)]
    pub fn add_note(&mut self, n: &Note) -> i64 {
        let id = db::note::create(&mut self.conn, n).unwrap();
        self.reload_notes();
        id
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{app, problem};
    use crate::model::Note;

    fn note(title: &str) -> Note {
        Note {
            title: title.into(),
            ..Note::default()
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
            app.add_note(&note(title));
        }
        // Same second: newest id first.
        let titles: Vec<_> = app.notes.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["C", "B", "A"]);

        app.move_note_cursor(10);
        assert_eq!(app.selected_note().unwrap().title, "A");
        app.move_note_cursor(-1);
        assert_eq!(app.selected_note().unwrap().title, "B");
        app.move_note_cursor(-10);
        assert_eq!(app.note_cursor, 0);
    }

    #[test]
    fn delete_moves_to_next() {
        let mut app = app();
        for title in ["A", "B", "C"] {
            app.add_note(&note(title)); // listed C, B, A
        }
        app.note_cursor = 1;
        app.delete_selected_note();
        assert_eq!(app.selected_note().unwrap().title, "A");
        app.delete_selected_note(); // last row: cursor moves up
        assert_eq!(app.selected_note().unwrap().title, "C");
        app.delete_selected_note();
        assert!(app.selected_note().is_none());
        app.delete_selected_note(); // no notes: nothing happens
        assert!(app.message.is_empty());
    }

    #[test]
    fn problem_changes_reach_the_notes() {
        let mut app = app();
        assert!(app.save_problem(&problem(&app, "Two Sum")));
        let p = app.selected().unwrap().clone();
        let mut n = note("Hashing");
        n.problem_ids = [p.id].into_iter().collect();
        app.add_note(&n);
        assert_eq!(app.problem_names[&p.id], "Two Sum");

        // Renamed: the note shows the new name.
        let mut renamed = p.clone();
        renamed.name = "2Sum".into();
        assert!(app.save_problem(&renamed));
        assert_eq!(app.problem_names[&p.id], "2Sum");

        // Deleted: the note stays, without the link.
        app.delete_selected();
        assert_eq!(app.notes.len(), 1);
        assert!(app.notes[0].problem_ids.is_empty());
        assert!(!app.problem_names.contains_key(&p.id));
    }
}
