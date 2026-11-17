//! The catalog: platforms, categories and topics (seeded, read-only).

use rusqlite::Connection;

use crate::error::Result;
use crate::model::{Category, Platform, Topic};

/// Every platform, by name (case-insensitive).
pub fn platforms(conn: &Connection) -> Result<Vec<Platform>> {
    let mut st =
        conn.prepare("SELECT id, name, color FROM platform ORDER BY name COLLATE NOCASE")?;
    let rows = st.query_map([], |row| {
        Ok(Platform {
            id: row.get(0)?,
            name: row.get(1)?,
            color: row.get(2)?, // NULL -> None
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Every category, by name (case-insensitive).
pub fn categories(conn: &Connection) -> Result<Vec<Category>> {
    let mut st =
        conn.prepare("SELECT id, name, icon FROM category ORDER BY name COLLATE NOCASE")?;
    let rows = st.query_map([], |row| {
        Ok(Category {
            id: row.get(0)?,
            name: row.get(1)?,
            icon: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Every topic, grouped by category name, then by topic name.
pub fn topics(conn: &Connection) -> Result<Vec<Topic>> {
    let mut st = conn.prepare(
        "SELECT t.id, t.name, t.category_id
         FROM topic t JOIN category c ON c.id = t.category_id
         ORDER BY c.name COLLATE NOCASE, t.name COLLATE NOCASE",
    )?;
    let rows = st.query_map([], |row| {
        Ok(Topic {
            id: row.get(0)?,
            name: row.get(1)?,
            category_id: row.get(2)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::db::testing::query_int;
    use crate::model::find;

    /// Same order as COLLATE NOCASE (ASCII case-insensitive).
    fn sorted_by_name<'a>(names: impl Iterator<Item = &'a str>) -> bool {
        let lower: Vec<String> = names.map(str::to_ascii_lowercase).collect();
        lower.is_sorted()
    }

    #[test]
    fn platforms_sorted_with_optional_color() {
        let conn = open_in_memory().unwrap();
        // A NULL color must come back as None, not as black.
        conn.execute("INSERT INTO platform (name, color) VALUES ('zz', NULL)", [])
            .unwrap();

        let list = platforms(&conn).unwrap();
        assert_eq!(
            list.len() as i64,
            query_int(&conn, "SELECT count(*) FROM platform")
        );
        assert!(sorted_by_name(list.iter().map(|p| p.name.as_str())));
        for p in &list {
            if p.name == "zz" {
                assert_eq!(p.color, None);
            } else {
                assert!(p.color.is_some_and(|c| c <= 0xFFFFFF), "{p:?}");
            }
        }
    }

    #[test]
    fn categories_sorted_with_optional_icon() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO category (name, icon) VALUES ('zz', NULL)", [])
            .unwrap();

        let list = categories(&conn).unwrap();
        assert_eq!(
            list.len() as i64,
            query_int(&conn, "SELECT count(*) FROM category")
        );
        assert!(sorted_by_name(list.iter().map(|c| c.name.as_str())));
        let zz = list.iter().find(|c| c.name == "zz").unwrap();
        assert_eq!(zz.icon, None);
    }

    #[test]
    fn every_topic_has_a_category() {
        let conn = open_in_memory().unwrap();
        let cats = categories(&conn).unwrap();
        let list = topics(&conn).unwrap();
        assert_eq!(
            list.len() as i64,
            query_int(&conn, "SELECT count(*) FROM topic")
        );
        for t in &list {
            assert!(find(&cats, t.category_id).is_some(), "{t:?}");
        }
    }

    #[test]
    fn error_on_a_database_without_tables() {
        let raw = Connection::open_in_memory().unwrap();
        assert!(platforms(&raw).is_err());
    }
}
