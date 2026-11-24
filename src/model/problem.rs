//! Problems, saved by the user.

use super::{Contest, HasId, Id, IdSet, Platform, Topic};

/// A problem saved by the user. `Problem::default()` is a new, empty one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Problem {
    /// 0 until it is stored in the database.
    pub id: Id<Problem>,
    pub name: String,
    pub url: String,
    pub platform_id: Id<Platform>,
    /// `None` if it does not come from a contest.
    pub contest_id: Option<Id<Contest>>,
    pub solved: bool,
    /// In the order they were added; the first one is shown in the list.
    pub topic_ids: IdSet<Topic>,
}

impl HasId for Problem {
    fn id(&self) -> Id<Self> {
        self.id
    }
}
