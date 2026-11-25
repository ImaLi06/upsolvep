//! Problems, saved by the user.

use super::{Contest, HasId, Id, IdSet, Platform, Topic};

/// What the user enters for a problem: everything but the id. Used to
/// create one and edited by the problem form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProblemFields {
    /// Its name.
    pub name: String,
    /// Its page.
    pub url: String,
    /// The judge it is on.
    pub platform_id: Id<Platform>,
    /// `None` if it does not come from a contest.
    pub contest_id: Option<Id<Contest>>,
    /// Marked solved.
    pub solved: bool,
    /// In the order they were added; the first one is shown in the list.
    pub topic_ids: IdSet<Topic>,
}

/// A stored problem.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// Its id in the database.
    pub id: Id<Problem>,
    /// What the user entered.
    pub fields: ProblemFields,
}

impl HasId for Problem {
    fn id(&self) -> Id<Self> {
        self.id
    }
}

#[cfg(test)]
impl ProblemFields {
    /// For tests: a problem named `name` on `platform_id`, with nothing else
    /// set.
    pub fn named(name: &str, platform_id: Id<Platform>) -> Self {
        ProblemFields {
            name: name.into(),
            url: String::new(),
            platform_id,
            contest_id: None,
            solved: false,
            topic_ids: IdSet::new(),
        }
    }
}
