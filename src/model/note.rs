//! Notes, written by the user.

use super::{HasId, IdSet};

/// A note: a title and a Markdown body (with LaTeX formulas), optionally
/// linked to topics and problems. It exists on its own: deleting a linked
/// problem or topic only removes the link.
///
/// `Note::default()` is a new, empty one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Note {
    /// 0 until it is stored in the database.
    pub id: i64,
    pub title: String,
    pub body: String,
    /// Unix time in seconds, set by the database (read-only for the app).
    pub created_at: i64,
    /// Unix time in seconds of the last save, set by the database.
    pub updated_at: i64,
    /// Linked topics, in the order they were added.
    pub topic_ids: IdSet,
    /// Linked problems, in the order they were added.
    pub problem_ids: IdSet,
}

impl HasId for Note {
    fn id(&self) -> i64 {
        self.id
    }
}
