//! `IdSet`: a set of database ids that keeps insertion order.

/// Set of database ids without duplicates, in insertion order.
///
/// Order matters: a problem's topics are stored and shown in this order (the
/// list shows the first one). Meant for small sets, so lookups are linear.
///
/// Two sets are equal when they hold the same ids, in any order.
#[derive(Debug, Clone, Default)]
pub struct IdSet(Vec<i64>);

impl IdSet {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add `id` if it is not already there. Returns true if it was added.
    pub fn insert(&mut self, id: i64) -> bool {
        if self.contains(id) {
            return false;
        }
        self.0.push(id);
        true
    }

    /// Remove `id` if present, keeping the order of the others. Returns true
    /// if it was there.
    pub fn remove(&mut self, id: i64) -> bool {
        match self.0.iter().position(|&x| x == id) {
            Some(i) => {
                self.0.remove(i);
                true
            }
            None => false,
        }
    }

    pub fn contains(&self, id: i64) -> bool {
        self.0.contains(&id)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The ids, in insertion order.
    pub fn iter(&self) -> impl Iterator<Item = i64> + '_ {
        self.0.iter().copied()
    }
}

impl PartialEq for IdSet {
    fn eq(&self, other: &Self) -> bool {
        // No duplicates and same size: a subset of `other` means equal.
        self.len() == other.len() && self.iter().all(|id| other.contains(id))
    }
}

impl Eq for IdSet {}

/// Build a set from ids; repeated ids are kept once. Allows
/// `let s: IdSet = [3, 1].into_iter().collect();`
impl FromIterator<i64> for IdSet {
    fn from_iter<I: IntoIterator<Item = i64>>(iter: I) -> Self {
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

    fn ids(s: &IdSet) -> Vec<i64> {
        s.iter().collect()
    }

    #[test]
    fn insert_contains_remove() {
        let mut s = IdSet::new();
        assert!(s.is_empty() && !s.contains(1));

        assert!(s.insert(10));
        assert!(s.insert(20));
        assert!(s.insert(30));
        assert!(!s.insert(20)); // duplicate: ignored
        assert_eq!(s.len(), 3);
        assert!(s.contains(20) && !s.contains(99));

        assert!(s.remove(10)); // first
        assert_eq!(ids(&s), [20, 30]); // order kept
        assert!(!s.remove(99)); // missing: no-op
        assert!(s.remove(30)); // last
        assert_eq!(ids(&s), [20]);
    }

    #[test]
    fn equality_ignores_order() {
        let a: IdSet = [3, 1].into_iter().collect();
        let mut b = a.clone();
        assert_eq!(ids(&b), [3, 1]);
        assert_eq!(a, b);

        b.remove(3);
        b.insert(3); // same ids, different order: still equal
        assert_eq!(ids(&b), [1, 3]);
        assert_eq!(a, b);

        b.insert(7);
        assert_ne!(a, b);
        assert_ne!(b, a);

        assert_eq!(IdSet::new(), IdSet::new());
    }

    #[test]
    fn collect_drops_duplicates() {
        let s: IdSet = [5, 2, 5, 9, 2].into_iter().collect();
        assert_eq!(ids(&s), [5, 2, 9]);
    }
}
