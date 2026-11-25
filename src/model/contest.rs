//! Contests, created by the user.

use super::{HasId, Id};

/// What the user enters for a contest: everything but the id. Used to
/// create one.
///
/// The same name repeats every year, so (name, year) identifies a contest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContestFields {
    /// Its name.
    pub name: String,
    /// The year it was held.
    pub year: i32,
    /// `None` if the contest has no official page.
    pub url: Option<String>,
}

/// A stored contest (ICPC World Finals 2019, ...): a problem may come from
/// one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contest {
    /// Its id in the database.
    pub id: Id<Contest>,
    /// What the user entered.
    pub fields: ContestFields,
}

impl HasId for Contest {
    fn id(&self) -> Id<Self> {
        self.id
    }
}
