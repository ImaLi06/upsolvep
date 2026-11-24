//! Notes, written by the user.

use jiff::Timestamp;

use super::{HasId, Id, IdSet, Problem, Topic};

/// A note: a title and a Markdown body (with LaTeX formulas), optionally
/// linked to topics and problems. It exists on its own: deleting a linked
/// problem or topic only removes the link.
///
/// `Note::default()` is a new, empty one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Note {
    /// 0 until it is stored in the database.
    pub id: Id<Note>,
    pub title: String,
    pub body: String,
    /// When it was created, set by the database (read-only for the app).
    pub created_at: Timestamp,
    /// When it was last saved, set by the database.
    pub updated_at: Timestamp,
    /// Linked topics, in the order they were added.
    pub topic_ids: IdSet<Topic>,
    /// Linked problems, in the order they were added.
    pub problem_ids: IdSet<Problem>,
}

impl HasId for Note {
    fn id(&self) -> Id<Self> {
        self.id
    }
}
