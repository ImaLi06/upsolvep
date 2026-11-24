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
pub use contest::Contest;
pub use filter::{CategoryTick, Filter, FilterStatus};
pub use id::Id;
pub use id_set::IdSet;
pub use note::Note;
pub use problem::Problem;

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

    #[test]
    fn find_by_id() {
        let contests = vec![
            Contest {
                id: Id::new(3),
                name: "ICPC WF".into(),
                year: 2019,
                url: None,
            },
            Contest {
                id: Id::new(7),
                name: "ICPC WF".into(),
                year: 2020,
                url: None,
            },
        ];
        assert_eq!(find(&contests, Id::new(7)).map(|c| c.year), Some(2020));
        assert!(find(&contests, Id::new(5)).is_none());
        assert!(find::<Contest>(&[], Id::new(3)).is_none());
    }
}
