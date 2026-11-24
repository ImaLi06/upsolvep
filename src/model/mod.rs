//! Plain data types: platforms, categories, topics, contests, problems and
//! filters, plus the filter's checkbox-tree rules.
//!
//! No SQLite and no terminal code here: this layer depends on nothing else in
//! the crate.

mod catalog;
mod contest;
mod filter;
mod id;
mod id_set;
mod note;
mod problem;

// Re-exported so the other layers write `model::Problem`, not
// `model::problem::Problem`.
pub use catalog::{Category, Platform, Rgb, Topic};
pub use contest::{Contest, ContestFields};
pub use filter::{CategoryTick, Filter, FilterStatus, Selection};
pub use id::Id;
pub use id_set::IdSet;
pub use note::{Note, NoteFields};
pub use problem::{Problem, ProblemFields};

/// Anything identified by a database id.
pub trait HasId: Sized {
    /// Its database id.
    fn id(&self) -> Id<Self>;
}

/// The item with this id, or `None` if the list has none.
pub fn find<T: HasId>(items: &[T], id: Id<T>) -> Option<&T> {
    items.iter().find(|item| item.id() == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contest(id: i64, year: i32) -> Contest {
        Contest {
            id: Id::new(id),
            fields: ContestFields {
                name: "ICPC WF".into(),
                year,
                url: None,
            },
        }
    }

    #[test]
    fn find_by_id() {
        let contests = vec![contest(3, 2019), contest(7, 2020)];
        assert_eq!(
            find(&contests, Id::new(7)).map(|c| c.fields.year),
            Some(2020)
        );
        assert!(find(&contests, Id::new(5)).is_none());
        assert!(find::<Contest>(&[], Id::new(3)).is_none());
    }
}
