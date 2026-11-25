//! `IdSet<T>`: a set of database ids of one entity that keeps insertion
//! order.

use std::fmt;

use super::Id;

/// Set of ids of `T` without duplicates, in insertion order.
///
/// Order matters: a problem's topics are stored and shown in this order (the
/// list shows the first one). Meant for small sets, so lookups are linear.
///
/// Two sets are equal when they hold the same ids, in any order.
///
/// `Clone`, `Default` and `Debug` are written by hand, like `Id`'s, so they
/// do not require them from `T`.
pub struct IdSet<T>(Vec<Id<T>>);

impl<T> IdSet<T> {
    /// An empty set.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add `id` if it is not already there. Returns true if it was added.
    pub fn insert(&mut self, id: Id<T>) -> bool {
        if self.contains(id) {
            return false;
        }
        self.0.push(id);
        true
    }

    /// Remove `id` if present, keeping the order of the others. Returns true
    /// if it was there.
    pub fn remove(&mut self, id: Id<T>) -> bool {
        match self.0.iter().position(|&x| x == id) {
            Some(i) => {
                self.0.remove(i);
                true
            }
            None => false,
        }
    }

    /// True if `id` is in the set.
    pub fn contains(&self, id: Id<T>) -> bool {
        self.0.contains(&id)
    }

    /// Number of ids.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// True if the set holds no ids.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The ids, in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = Id<T>> + '_ {
        self.0.iter().copied()
    }
}

impl<T> Default for IdSet<T> {
    fn default() -> Self {
        IdSet(Vec::new())
    }
}

impl<T> Clone for IdSet<T> {
    fn clone(&self) -> Self {
        IdSet(self.0.clone())
    }
}

impl<T> fmt::Debug for IdSet<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(self.iter()).finish()
    }
}

impl<T> PartialEq for IdSet<T> {
    fn eq(&self, other: &Self) -> bool {
        // No duplicates and same size: a subset of `other` means equal.
        self.len() == other.len() && self.iter().all(|id| other.contains(id))
    }
}

impl<T> Eq for IdSet<T> {}

/// Build a set from ids; repeated ids are kept once. Allows
/// `let s: IdSet<Topic> = [a, b].into_iter().collect();`
impl<T> FromIterator<Id<T>> for IdSet<T> {
    fn from_iter<I: IntoIterator<Item = Id<T>>>(iter: I) -> Self {
        let mut set = IdSet::new();
        for id in iter {
            set.insert(id);
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Thing;

    /// A set of `Thing` ids, from raw values.
    fn set(raw: &[i64]) -> IdSet<Thing> {
        raw.iter().map(|&r| Id::new(r)).collect()
    }

    fn ids(s: &IdSet<Thing>) -> Vec<i64> {
        s.iter().map(Id::get).collect()
    }

    #[test]
    fn insert_contains_remove() {
        let id = Id::<Thing>::new;
        let mut s = IdSet::new();
        assert!(s.is_empty() && !s.contains(id(1)));

        assert!(s.insert(id(10)));
        assert!(s.insert(id(20)));
        assert!(s.insert(id(30)));
        assert!(!s.insert(id(20))); // duplicate: ignored
        assert_eq!(s.len(), 3);
        assert!(s.contains(id(20)) && !s.contains(id(99)));

        assert!(s.remove(id(10))); // first
        assert_eq!(ids(&s), [20, 30]); // order kept
        assert!(!s.remove(id(99))); // missing: no-op
        assert!(s.remove(id(30))); // last
        assert_eq!(ids(&s), [20]);
    }

    #[test]
    fn equality_ignores_order() {
        let a = set(&[3, 1]);
        let mut b = a.clone();
        assert_eq!(ids(&b), [3, 1]);
        assert_eq!(a, b);

        b.remove(Id::new(3));
        b.insert(Id::new(3)); // same ids, different order: still equal
        assert_eq!(ids(&b), [1, 3]);
        assert_eq!(a, b);

        b.insert(Id::new(7));
        assert_ne!(a, b);
        assert_ne!(b, a);

        assert_eq!(IdSet::<Thing>::new(), IdSet::new());
    }

    #[test]
    fn collect_drops_duplicates() {
        assert_eq!(ids(&set(&[5, 2, 5, 9, 2])), [5, 2, 9]);
    }

    #[test]
    fn debug_lists_ids_in_order() {
        assert_eq!(format!("{:?}", set(&[2, 1])), "{Id(2), Id(1)}");
    }
}
