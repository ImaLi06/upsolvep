//! Problems, saved by the user.

use super::{HasId, IdSet};

/// A problem saved by the user. `Problem::default()` is a new, empty one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Problem {
    /// 0 until it is stored in the database.
    pub id: i64,
    pub name: String,
    pub url: String,
    pub platform_id: i64,
    /// `None` if it does not come from a contest.
    pub contest_id: Option<i64>,
    pub solved: bool,
    /// In the order they were added; the first one is shown in the list.
    pub topic_ids: IdSet,
}

impl HasId for Problem {
    fn id(&self) -> i64 {
        self.id
    }
}
