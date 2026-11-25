//! The catalog: platforms, categories and topics. Seeded, read-only from the
//! app.

use super::{HasId, Id};

/// A judge (Codeforces, AtCoder, ...).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Platform {
    /// Its id.
    pub id: Id<Platform>,
    /// Its name.
    pub name: String,
    /// `None` if it has no colour.
    pub color: Option<Rgb>,
}

/// A colour as red, green and blue levels (0 to 255 each).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

/// A group of topics (Graph Theory, ...), used for broad filtering.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Category {
    /// Its id.
    pub id: Id<Category>,
    /// Its name.
    pub name: String,
    /// Shown next to its topics (e.g. a Nerd Font glyph); `None` if none.
    pub icon: Option<String>,
}

/// A technique (Segment tree, Dijkstra, ...). Belongs to one category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Topic {
    /// Its id.
    pub id: Id<Topic>,
    /// Its name.
    pub name: String,
    /// The category it belongs to.
    pub category_id: Id<Category>,
}

impl HasId for Platform {
    fn id(&self) -> Id<Self> {
        self.id
    }
}

impl HasId for Category {
    fn id(&self) -> Id<Self> {
        self.id
    }
}

impl HasId for Topic {
    fn id(&self) -> Id<Self> {
        self.id
    }
}
