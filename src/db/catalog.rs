//! The catalog: platforms, categories and topics (seeded, read-only).

use rusqlite::Connection;
use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ValueRef};

use crate::error::Result;
use crate::model::{Category, Platform, Rgb, Topic};

/// `platform.color` (an INTEGER 0xRRGGBB) -> `Rgb`. Implemented here, not in
/// model/, so the model does not depend on rusqlite. Nothing writes an `Rgb`
/// (the seed stores the integers), so there is no `ToSql`.
impl FromSql for Rgb {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let n = i64::column_result(value)?;
        // The schema's CHECK keeps it in range; a value outside it would
        // lose bits, so it is refused rather than cut.
        let [.., r, g, b] = u32::try_from(n)
            .ok()
            .filter(|&c| c <= 0xFF_FFFF)
            .ok_or(FromSqlError::OutOfRange(n))?
            .to_be_bytes();
        Ok(Rgb { r, g, b })
    }
}

/// Every platform, by name (case-insensitive).
///
/// # Errors
///
/// `Error::Db` if the query fails or a stored colour is out of range.
pub fn load_platforms(conn: &Connection) -> Result<Vec<Platform>> {
    let mut st =
        conn.prepare("SELECT id, name, color FROM platform ORDER BY name COLLATE NOCASE")?;
    let rows = st.query_map([], |row| {
        Ok(Platform {
            id: row.get(0)?,
            name: row.get(1)?,
            color: row.get(2)?, // NULL -> None, through FromSql above
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Every category, by name (case-insensitive).
///
/// # Errors
///
/// `Error::Db` if the query fails.
pub fn load_categories(conn: &Connection) -> Result<Vec<Category>> {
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
///
/// # Errors
///
/// `Error::Db` if the query fails.
pub fn load_topics(conn: &Connection) -> Result<Vec<Topic>> {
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

        let list = load_platforms(&conn).unwrap();
        assert_eq!(
            list.len() as i64,
            query_int(&conn, "SELECT count(*) FROM platform")
        );
        assert!(sorted_by_name(list.iter().map(|p| p.name.as_str())));
        for p in &list {
            if p.name == "zz" {
                assert_eq!(p.color, None);
            } else {
                assert!(p.color.is_some(), "{p:?}");
            }
        }
    }

    #[test]
    fn color_splits_into_levels_and_rejects_out_of_range() {
        let conn = Connection::open_in_memory().unwrap();
        let color = |sql: &str| conn.query_row(sql, [], |r| r.get::<_, Rgb>(0));
        assert_eq!(
            color("SELECT 0x1F8ACB").unwrap(),
            Rgb {
                r: 0x1F,
                g: 0x8A,
                b: 0xCB
            }
        );
        assert_eq!(color("SELECT 0").unwrap(), Rgb { r: 0, g: 0, b: 0 });
        // Too big is refused, not cut to its low bytes; so is negative.
        for bad in [0x100_0000, -1] {
            assert!(
                matches!(
                    color(&format!("SELECT {bad}")),
                    Err(rusqlite::Error::IntegralValueOutOfRange(0, n)) if n == bad
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn categories_sorted_with_optional_icon() {
        let conn = open_in_memory().unwrap();
        conn.execute("INSERT INTO category (name, icon) VALUES ('zz', NULL)", [])
            .unwrap();

        let list = load_categories(&conn).unwrap();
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
        let cats = load_categories(&conn).unwrap();
        let list = load_topics(&conn).unwrap();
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
        assert!(load_platforms(&raw).is_err());
    }
}
