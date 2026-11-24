//! Filters: which problems to show, and the checkbox-tree rules used to edit
//! them.

use super::{Category, HasId, Id, IdSet, Topic};

/// Which problems to show by status. The values are the ones stored in
/// `saved_filter.status`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FilterStatus {
    #[default]
    All = 0,
    Unsolved = 1,
    Solved = 2,
}

impl FilterStatus {
    /// The next one in the cycle all -> unsolved -> solved -> all.
    pub fn next(self) -> Self {
        match self {
            FilterStatus::All => FilterStatus::Unsolved,
            FilterStatus::Unsolved => FilterStatus::Solved,
            FilterStatus::Solved => FilterStatus::All,
        }
    }
}

/// From the stored value; an unknown value is returned as the error.
impl TryFrom<i64> for FilterStatus {
    type Error = i64;

    fn try_from(value: i64) -> Result<Self, Self::Error> {
        match value {
            0 => Ok(FilterStatus::All),
            1 => Ok(FilterStatus::Unsolved),
            2 => Ok(FilterStatus::Solved),
            other => Err(other),
        }
    }
}

/// How a category is shown in the checkbox tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoryTick {
    /// `[ ]` no topic of the category.
    Empty,
    /// `[-]` some of them.
    Partial,
    /// `[x]` the category (all of them).
    Full,
}

/// Which problems to show.
///
/// A problem matches when its status matches and, if any category or topic
/// is selected, it has at least one selected topic or one topic inside a
/// selected category (selecting a category = selecting all its topics).
/// Nothing selected means no restriction by topic.
///
/// `Filter::default()` matches every problem.
///
/// # Checkbox tree
///
/// Categories and topics are ticked like a checkbox tree:
///
/// - Ticking a category ticks all its topics; unticking it unticks them.
/// - Ticking the last unticked topic of a category ticks the category.
/// - Unticking one topic of a ticked category unticks the category; its
///   other topics stay ticked.
///
/// Canonical form, kept by the `toggle_*` methods: a fully ticked category
/// is stored as its category id only (none of its topic ids); a partly
/// ticked one as the ids of its ticked topics only. `topics` is always the
/// whole catalog, used to know which topics belong to a category.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filter {
    /// `saved_filter` id; 0 until it is stored.
    pub id: Id<Filter>,
    /// `None` for a filter that was never saved.
    pub name: Option<String>,
    pub is_default: bool,
    pub status: FilterStatus,
    pub category_ids: IdSet<Category>,
    pub topic_ids: IdSet<Topic>,
}

impl Filter {
    /// True if some category or topic is selected.
    pub fn has_selection(&self) -> bool {
        !self.category_ids.is_empty() || !self.topic_ids.is_empty()
    }

    /// True if both select the same problems: same status, categories and
    /// topics (order ignored). Name and id are not compared.
    pub fn same_selection(&self, other: &Filter) -> bool {
        self.status == other.status
            && self.category_ids == other.category_ids
            && self.topic_ids == other.topic_ids
    }

    /// How category `category_id` is ticked.
    pub fn category_tick(&self, topics: &[Topic], category_id: Id<Category>) -> CategoryTick {
        if self.category_ids.contains(category_id) {
            return CategoryTick::Full;
        }
        let some_ticked = topics_of(topics, category_id).any(|t| self.topic_ids.contains(t.id));
        if some_ticked {
            CategoryTick::Partial
        } else {
            CategoryTick::Empty
        }
    }

    /// True if `t` is ticked, directly or through its category.
    pub fn topic_ticked(&self, t: &Topic) -> bool {
        self.topic_ids.contains(t.id) || self.category_ids.contains(t.category_id)
    }

    /// Tick or untick category `category_id` and all its topics.
    pub fn toggle_category(&mut self, topics: &[Topic], category_id: Id<Category>) {
        if self.category_ids.remove(category_id) {
            // [x] -> [ ]
            self.drop_topics_of(topics, category_id);
        } else {
            // [ ] or [-] -> [x]
            self.promote(topics, category_id);
        }
    }

    /// Tick or untick topic `t`, updating its category.
    pub fn toggle_topic(&mut self, topics: &[Topic], t: &Topic) {
        let cat = t.category_id;

        if self.category_ids.remove(cat) {
            // The category was complete: keep every other topic ticked.
            for other in topics_of(topics, cat).filter(|u| u.id != t.id) {
                self.topic_ids.insert(other.id);
            }
            return;
        }

        if self.topic_ids.remove(t.id) {
            return;
        }

        self.topic_ids.insert(t.id);
        // That was the last one missing: the whole category is ticked now.
        if self.all_topics_ticked(topics, cat) {
            self.promote(topics, cat);
        }
    }

    /// Bring a filter loaded from the database to canonical form (it may
    /// hold a category together with some of its topics, or every topic of
    /// a category). Which problems it selects does not change.
    pub fn normalize(&mut self, topics: &[Topic]) {
        // A ticked category already includes its topics. (The ids are
        // copied first: we cannot read category_ids while drop_topics_of
        // borrows the whole filter mutably.)
        let ticked: Vec<Id<Category>> = self.category_ids.iter().collect();
        for cat in ticked {
            self.drop_topics_of(topics, cat);
        }

        // Every topic of a category ticked: store the category instead.
        for t in topics {
            let cat = t.category_id;
            if !self.category_ids.contains(cat) && self.all_topics_ticked(topics, cat) {
                self.promote(topics, cat);
            }
        }
    }

    /// Remove every topic of `category_id` from the ticked topics.
    fn drop_topics_of(&mut self, topics: &[Topic], category_id: Id<Category>) {
        for t in topics_of(topics, category_id) {
            self.topic_ids.remove(t.id);
        }
    }

    /// True if the category has topics and all of them are in `topic_ids`.
    fn all_topics_ticked(&self, topics: &[Topic], category_id: Id<Category>) -> bool {
        let mut in_category = topics_of(topics, category_id).peekable();
        in_category.peek().is_some() && in_category.all(|t| self.topic_ids.contains(t.id))
    }

    /// Replace the topics of a complete category by the category itself.
    fn promote(&mut self, topics: &[Topic], category_id: Id<Category>) {
        self.drop_topics_of(topics, category_id);
        self.category_ids.insert(category_id);
    }
}

impl HasId for Filter {
    fn id(&self) -> Id<Self> {
        self.id
    }
}

/// The topics of the catalog that belong to `category_id`.
fn topics_of(topics: &[Topic], category_id: Id<Category>) -> impl Iterator<Item = &Topic> {
    topics.iter().filter(move |t| t.category_id == category_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::find;

    /// A small hand-made catalog:
    ///   category 1: topics 10, 11, 12
    ///   category 2: topic 20
    fn catalog() -> Vec<Topic> {
        [(10, 1), (11, 1), (12, 1), (20, 2)]
            .into_iter()
            .map(|(id, category_id)| Topic {
                id: Id::new(id),
                name: format!("t{id}"),
                category_id: Id::new(category_id),
            })
            .collect()
    }

    fn topic(topics: &[Topic], id: i64) -> &Topic {
        find(topics, Id::new(id)).unwrap()
    }

    /// Category `raw` of the hand-made catalog.
    fn cat(raw: i64) -> Id<Category> {
        Id::new(raw)
    }

    /// A set of ids from raw values.
    fn set<T>(raw: &[i64]) -> IdSet<T> {
        raw.iter().map(|&r| Id::new(r)).collect()
    }

    #[test]
    fn status_cycles_and_round_trips() {
        let mut s = FilterStatus::default();
        assert_eq!(s, FilterStatus::All);
        for expected in [
            FilterStatus::Unsolved,
            FilterStatus::Solved,
            FilterStatus::All,
        ] {
            s = s.next();
            assert_eq!(s, expected);
        }

        for s in [
            FilterStatus::All,
            FilterStatus::Unsolved,
            FilterStatus::Solved,
        ] {
            assert_eq!(FilterStatus::try_from(s as i64), Ok(s));
        }
        assert_eq!(FilterStatus::try_from(3), Err(3));
    }

    #[test]
    fn has_selection() {
        let mut f = Filter::default();
        assert_eq!(f.status, FilterStatus::All);
        assert!(f.name.is_none() && f.id == Id::default());
        assert!(!f.has_selection());

        f.topic_ids.insert(Id::new(1));
        assert!(f.has_selection());
        f.topic_ids.remove(Id::new(1));
        f.category_ids.insert(cat(2));
        assert!(f.has_selection());
    }

    #[test]
    fn same_selection() {
        let src = Filter {
            id: Id::new(4),
            name: Some("Graphs".into()),
            status: FilterStatus::Solved,
            category_ids: set(&[2]),
            topic_ids: set(&[5]),
            ..Filter::default()
        };

        let mut dst = src.clone();
        dst.id = Id::new(9);
        dst.name = None; // name and id are not compared
        assert!(dst.same_selection(&src));

        dst.topic_ids.insert(Id::new(6));
        assert!(!dst.same_selection(&src));
        assert_eq!(src.topic_ids.len(), 1, "a clone is independent");

        dst.topic_ids.remove(Id::new(6));
        dst.status = FilterStatus::All;
        assert!(!dst.same_selection(&src));
    }

    #[test]
    fn category_ticks_all() {
        let topics = catalog();
        let mut f = Filter::default();
        assert_eq!(f.category_tick(&topics, cat(1)), CategoryTick::Empty);

        f.toggle_category(&topics, cat(1));
        assert_eq!(f.category_tick(&topics, cat(1)), CategoryTick::Full);
        assert!(f.topic_ticked(topic(&topics, 10)) && f.topic_ticked(topic(&topics, 12)));
        assert!(!f.topic_ticked(topic(&topics, 20))); // other category untouched
        // Canonical: stored as the category only.
        assert!(f.category_ids.len() == 1 && f.topic_ids.is_empty());

        f.toggle_category(&topics, cat(1)); // untick
        assert_eq!(f.category_tick(&topics, cat(1)), CategoryTick::Empty);
        assert!(!f.topic_ticked(topic(&topics, 10)));
        assert!(!f.has_selection());
    }

    #[test]
    fn last_topic_ticks_category() {
        let topics = catalog();
        let mut f = Filter::default();
        f.toggle_topic(&topics, topic(&topics, 10));
        assert_eq!(f.category_tick(&topics, cat(1)), CategoryTick::Partial);
        f.toggle_topic(&topics, topic(&topics, 11));
        assert_eq!(f.category_tick(&topics, cat(1)), CategoryTick::Partial);

        f.toggle_topic(&topics, topic(&topics, 12)); // the last one
        assert_eq!(f.category_tick(&topics, cat(1)), CategoryTick::Full);
        assert!(f.category_ids.contains(cat(1)) && f.topic_ids.is_empty());

        // A category with a single topic is promoted at once.
        f.toggle_topic(&topics, topic(&topics, 20));
        assert_eq!(f.category_tick(&topics, cat(2)), CategoryTick::Full);
    }

    #[test]
    fn untick_topic_of_full_category() {
        let topics = catalog();
        let mut f = Filter::default();
        f.toggle_category(&topics, cat(1));

        f.toggle_topic(&topics, topic(&topics, 11));
        assert_eq!(f.category_tick(&topics, cat(1)), CategoryTick::Partial);
        assert!(!f.category_ids.contains(cat(1)));
        assert!(f.topic_ticked(topic(&topics, 10)) && f.topic_ticked(topic(&topics, 12)));
        assert!(!f.topic_ticked(topic(&topics, 11)));

        // Ticking it again completes the category.
        f.toggle_topic(&topics, topic(&topics, 11));
        assert_eq!(f.category_tick(&topics, cat(1)), CategoryTick::Full);
        assert!(f.topic_ids.is_empty());
    }

    #[test]
    fn partial_category_click_ticks_all() {
        let topics = catalog();
        let mut f = Filter::default();
        f.toggle_topic(&topics, topic(&topics, 10));

        f.toggle_category(&topics, cat(1)); // [-] -> [x]
        assert_eq!(f.category_tick(&topics, cat(1)), CategoryTick::Full);
        assert!(f.topic_ids.is_empty());
    }

    #[test]
    fn normalize() {
        let topics = catalog();
        // As it could come from the database: category 1 plus one of its
        // topics, and every topic of category 2 listed one by one.
        let mut f = Filter {
            category_ids: set(&[1]),
            topic_ids: set(&[10, 20]),
            ..Filter::default()
        };

        f.normalize(&topics);
        assert!(f.topic_ids.is_empty());
        assert!(f.category_ids.contains(cat(1)) && f.category_ids.contains(cat(2)));

        // Already canonical: nothing changes.
        let mut g = Filter {
            topic_ids: set(&[10]),
            ..Filter::default()
        };
        let before = g.clone();
        g.normalize(&topics);
        assert_eq!(g, before);
    }
}
