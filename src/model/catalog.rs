//! The catalog: platforms, categories and topics. Seeded, read-only from the
//! app.

use super::HasId;

/// A judge (Codeforces, AtCoder, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Platform {
    pub id: i64,
    pub name: String,
    /// 0xRRGGBB; `None` if it has no colour.
    pub color: Option<u32>,
}

/// A group of topics (Graph Theory, ...), used for broad filtering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    pub id: i64,
    pub name: String,
    /// Shown next to its topics (e.g. a Nerd Font glyph); `None` if none.
    pub icon: Option<String>,
}

/// A technique (Segment tree, Dijkstra, ...). Belongs to one category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topic {
    pub id: i64,
    pub name: String,
    pub category_id: i64,
}

impl HasId for Platform {
    fn id(&self) -> i64 {
        self.id
    }
}

impl HasId for Category {
    fn id(&self) -> i64 {
        self.id
    }
}

impl HasId for Topic {
    fn id(&self) -> i64 {
        self.id
    }
}
