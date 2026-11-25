//! Notes, written by the user.

use jiff::Timestamp;

use super::{HasId, Id, IdSet, Problem, Topic};

/// What the user writes in a note: a title and a Markdown body (with LaTeX
/// formulas), optionally linked to topics and problems. Used to create and
/// update one, and edited by the note editor.
///
/// `NoteFields::default()` is a new, empty note.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoteFields {
    /// Its title.
    pub title: String,
    /// Markdown text.
    pub body: String,
    /// Linked topics, in the order they were added.
    pub topic_ids: IdSet<Topic>,
    /// Linked problems, in the order they were added.
    pub problem_ids: IdSet<Problem>,
}

/// A stored note. It exists on its own: deleting a linked problem or topic
/// only removes the link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Its id in the database.
    pub id: Id<Note>,
    /// When it was created, set by the database (read-only for the app).
    pub created_at: Timestamp,
    /// When it was last saved, set by the database.
    pub updated_at: Timestamp,
    /// What the user wrote.
    pub fields: NoteFields,
}

impl HasId for Note {
    fn id(&self) -> Id<Self> {
        self.id
    }
}

#[cfg(test)]
impl Note {
    /// For tests that need no database: a note as if loaded, titled `title`
    /// with `body`, id 1, both times at the Unix epoch.
    pub fn fake(title: &str, body: &str) -> Self {
        Note {
            id: Id::new(1),
            created_at: Timestamp::UNIX_EPOCH,
            updated_at: Timestamp::UNIX_EPOCH,
            fields: NoteFields {
                title: title.into(),
                body: body.into(),
                ..NoteFields::default()
            },
        }
    }
}
