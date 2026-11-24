//! Contests, created by the user from the problem form.
//!
//! Invalid data (empty name, year <= 0, a (name, year) pair that already
//! exists) is rejected by the schema with a constraint error.

use rusqlite::{Connection, params};

use crate::error::{Entity, Error, Result};
use crate::model::{Contest, ContestFields, Id};

/// Insert a contest with fields `c` and return its id.
///
/// # Errors
///
/// - `Error::Duplicate` if a contest with that name and year exists.
/// - `Error::EmptyField` if the name is empty.
/// - `Error::Invalid` if the year is not positive.
/// - `Error::Db` for any other database failure.
pub fn create(conn: &Connection, c: &ContestFields) -> Result<Id<Contest>> {
    conn.execute(
        "INSERT INTO contest (name, year, url) VALUES (?1, ?2, ?3)",
        params![c.name, c.year, c.url], // url None -> NULL
    )
    .map_err(Error::on(Entity::Contest))?;
    Ok(Id::new(conn.last_insert_rowid()))
}

/// Every contest, newest year first, then by name.
///
/// # Errors
///
/// `Error::Db` if the query fails or a stored year does not fit in an `i32`.
pub fn load(conn: &Connection) -> Result<Vec<Contest>> {
    let mut st = conn.prepare_cached(
        "SELECT id, name, year, url FROM contest
         ORDER BY year DESC, name COLLATE NOCASE",
    )?;
    let rows = st.query_map([], |row| {
        Ok(Contest {
            id: row.get(0)?,
            fields: ContestFields {
                name: row.get(1)?,
                year: row.get(2)?,
                url: row.get(3)?,
            },
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::db::testing::query_int;

    fn contest(name: &str, year: i32, url: Option<&str>) -> ContestFields {
        ContestFields {
            name: name.into(),
            year,
            url: url.map(String::from),
        }
    }

    #[test]
    fn create_and_load() {
        let conn = open_in_memory().unwrap();
        let a = create(
            &conn,
            &contest("ICPC World Finals", 2019, Some("https://icpc.global")),
        )
        .unwrap();
        let b = create(&conn, &contest("ICPC World Finals", 2021, None)).unwrap();
        let c = create(&conn, &contest("ACM Regional", 2021, None)).unwrap();
        assert!(a != b && b != c);

        // Newest year first, then by name.
        let list = load(&conn).unwrap();
        let ids: Vec<Id<Contest>> = list.iter().map(|c| c.id).collect();
        assert_eq!(ids, [c, b, a]);
        assert_eq!(list[0].fields.name, "ACM Regional");
        assert_eq!(list[1].fields.url, None);
        assert_eq!(list[2].fields.year, 2019);
        assert_eq!(list[2].fields.url.as_deref(), Some("https://icpc.global"));
    }

    #[test]
    fn create_rejects_invalid() {
        let conn = open_in_memory().unwrap();
        create(&conn, &contest("ICPC World Finals", 2019, None)).unwrap();
        let before = query_int(&conn, "SELECT count(*) FROM contest");

        let err = create(&conn, &contest("ICPC World Finals", 2019, None)).unwrap_err();
        assert!(
            matches!(
                err,
                Error::Duplicate {
                    entity: Entity::Contest,
                    ..
                }
            ),
            "{err:?}"
        );
        let err = create(&conn, &contest("", 2020, None)).unwrap_err();
        assert!(
            matches!(
                err,
                Error::EmptyField {
                    entity: Entity::Contest,
                    ..
                }
            ),
            "{err:?}"
        );
        let err = create(&conn, &contest("Bad year", 0, None)).unwrap_err();
        assert!(
            matches!(
                err,
                Error::Invalid {
                    entity: Entity::Contest,
                    ..
                }
            ),
            "{err:?}"
        );
        assert_eq!(query_int(&conn, "SELECT count(*) FROM contest"), before);
    }

    #[test]
    fn load_empty() {
        let conn = open_in_memory().unwrap();
        assert!(load(&conn).unwrap().is_empty());
    }
}
