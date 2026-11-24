//! `Id<T>`: the database id of one entity, typed so that an id of one entity
//! never fits where another is expected.

use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

/// The database id of a `T` (`Id<Problem>`, `Id<Topic>`, ...).
///
/// The traits are written by hand: deriving them would require `T` itself to
/// be `Copy`, `Eq`, ..., which an entity like `Problem` is not.
pub struct Id<T> {
    raw: i64,
    // `fn() -> T`: says "about a T" without owning one, so `Id<T>` stays
    // `Send`, `Sync` and `Copy` whatever `T` is.
    entity: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    /// The id stored in the database as `raw`.
    pub const fn new(raw: i64) -> Self {
        Id {
            raw,
            entity: PhantomData,
        }
    }

    /// The value stored in the database.
    pub const fn get(self) -> i64 {
        self.raw
    }
}

/// Temporary: 0 means "not stored yet". Also the platform of a new problem
/// when the catalog has none (the save is then rejected). Goes away once each
/// entity has a fields type without an id (REFACTOR.md, R2.4–R2.7).
impl<T> Default for Id<T> {
    fn default() -> Self {
        Id::new(0)
    }
}

impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Id<T> {}

impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.raw == other.raw
    }
}

impl<T> Eq for Id<T> {}

impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Id<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.raw.cmp(&other.raw)
    }
}

impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.raw.hash(state);
    }
}

/// `Id(7)`: the entity is left out, it is in the type.
impl<T> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({})", self.raw)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    struct Thing;

    #[test]
    fn compares_by_value() {
        let a: Id<Thing> = Id::new(3);
        let b = a; // Copy, although `Thing` is not
        assert_eq!(a, b);
        assert!(Id::<Thing>::new(2) < a);
        assert_eq!(a.get(), 3);
        assert_eq!(format!("{a:?}"), "Id(3)");

        let set: HashSet<Id<Thing>> = [a, b, Id::new(4)].into_iter().collect();
        assert_eq!(set.len(), 2);
    }
}
