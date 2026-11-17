//! Plain data types: platforms, categories, topics, contests, problems and
//! filters, plus the filter's checkbox-tree rules.
//!
//! No SQLite and no terminal code here: this layer depends on nothing else in
//! the crate.

mod catalog;
mod contest;
mod filter;
mod id_set;
mod note;
mod problem;

// Re-exported so the other layers write `model::Problem`, not
// `model::problem::Problem`.
pub use catalog::{Category, Platform, Topic};
pub use contest::Contest;
pub use filter::{CategoryTick, Filter, FilterStatus};
pub use id_set::IdSet;
pub use note::Note;
pub use problem::Problem;

/// Anything identified by a database id.
pub trait HasId {
    fn id(&self) -> i64;
}

/// The item with this id, or `None` if the list has none.
pub fn find<T: HasId>(items: &[T], id: i64) -> Option<&T> {
    items.iter().find(|item| item.id() == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_by_id() {
        let contests = vec![
            Contest {
                id: 3,
                name: "ICPC WF".into(),
                year: 2019,
                url: None,
            },
            Contest {
                id: 7,
                name: "ICPC WF".into(),
                year: 2020,
                url: None,
            },
        ];
        assert_eq!(find(&contests, 7).map(|c| c.year), Some(2020));
        assert!(find(&contests, 5).is_none());
        assert!(find::<Contest>(&[], 3).is_none());
    }
}
