//! Contests, created by the user.

use super::{HasId, Id};

/// Competition a problem comes from (ICPC World Finals 2019, ...).
///
/// The same name repeats every year, so (name, year) identifies a contest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Contest {
    /// 0 until it is stored in the database.
    pub id: Id<Contest>,
    pub name: String,
    pub year: i32,
    /// `None` if the contest has no official page.
    pub url: Option<String>,
}

impl HasId for Contest {
    fn id(&self) -> Id<Self> {
        self.id
    }
}
