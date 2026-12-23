//! Database layer: opening the connection, schema, seed data and one
//! repository per entity.
//!
//! Each function runs one operation and knows nothing about the screen.
//! Depends on `model`.

// The repositories: one module per entity.
pub mod catalog;
pub mod contest;
pub mod filter;
pub mod note;
pub mod problem;

mod id;
mod links;
mod seed;

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use crate::error::{Entity, Error, Result};

/// Wait this long for a lock held by another process before failing.
const BUSY_TIMEOUT: Duration = Duration::from_secs(2);

/// Room for every `prepare_cached` statement (at most 24 today: 4 per
/// junction table, plus the list reloads). rusqlite's default of 16 is too
/// small, so some would be compiled again on every use.
const STATEMENT_CACHE: usize = 32;

/// Tables and indexes, embedded in the binary at compile time.
const SCHEMA: &str = include_str!("schema.sql");

/// Open (or create) the database at `path`: foreign keys on, missing tables
/// created, seed data applied.
///
/// # Errors
///
/// `Error::Open` with `path` and the cause, whatever step failed. SQLite
/// reads the file lazily, so a file that is not a database only fails in
/// `init`; it is wrapped too.
pub fn open(path: &Path) -> Result<Connection> {
    Connection::open(path)
        .map_err(Error::from)
        .and_then(init)
        .map_err(|source| Error::Open {
            path: path.to_owned(),
            source: Box::new(source),
        })
}

/// `Ok` if a write changed at least one row, else `NotFound` for `entity`:
/// an update or delete that matches no row must not succeed silently.
///
/// # Errors
///
/// `Error::NotFound { entity }` if `changed` is 0.
fn expect_changed(changed: usize, entity: Entity) -> Result<()> {
    if changed == 0 {
        return Err(Error::NotFound { entity });
    }
    Ok(())
}

/// A fresh in-memory database with schema and seed, for tests.
///
/// # Errors
///
/// `Error::Db` if any setup step fails.
#[cfg(test)]
pub fn open_in_memory() -> Result<Connection> {
    init(Connection::open_in_memory()?)
}

fn init(mut conn: Connection) -> Result<Connection> {
    conn.busy_timeout(BUSY_TIMEOUT)?;
    conn.set_prepared_statement_cache_capacity(STATEMENT_CACHE);

    // Off by default, and per connection. Must be set outside a transaction.
    conn.pragma_update(None, "foreign_keys", true)?;

    // Schema and seed all or nothing. If anything below fails, `?` returns
    // early, `tx` is dropped without commit() and SQLite rolls back.
    let tx = conn.transaction()?;
    tx.execute_batch(SCHEMA)?;
    seed::run(&tx)?;
    tx.commit()?;

    Ok(conn)
}

/// Helpers shared by the repository tests.
#[cfg(test)]
pub mod testing {
    use rusqlite::Connection;

    use crate::model::Id;

    /// Run a query that returns one integer (e.g. `SELECT count(*) ...`).
    pub fn query_int(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    /// Run a query that returns one id (e.g. `SELECT min(id) FROM topic`).
    pub fn query_id<T>(conn: &Connection, sql: &str) -> Id<T> {
        Id::new(query_int(conn, sql))
    }

    /// An id of any entity that no row has: for missing rows and bad links.
    pub fn unknown<T>() -> Id<T> {
        Id::new(999_999)
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;
    use std::fs;

    use super::testing::query_int;
    use super::*;
    use crate::paths::tests::TempDir;

    #[test]
    fn foreign_keys_are_on() {
        let conn = open_in_memory().unwrap();
        let on: bool = conn
            .pragma_query_value(None, "foreign_keys", |row| row.get(0))
            .unwrap();
        assert!(on);

        // And enforced: platform 999999 does not exist.
        let result = conn.execute(
            "INSERT INTO problem (name, url, platform_id) VALUES ('p', '', 999999)",
            [],
        );
        assert!(result.is_err());
    }

    #[test]
    fn strict_tables_reject_wrong_types() {
        let conn = open_in_memory().unwrap();
        let result = conn.execute(
            "INSERT INTO contest (name, year) VALUES ('ICPC', 'not a year')",
            [],
        );
        assert!(result.is_err());
    }

    #[test]
    fn open_creates_then_reopens() {
        let dir = TempDir::new("db-reopen");
        fs::create_dir_all(&dir.0).unwrap();
        let path = dir.0.join("problems.db");
        open(&path).unwrap();
        let conn = open(&path).unwrap(); // schema and seed applied again
        assert!(query_int(&conn, "SELECT count(*) FROM platform") > 0);
    }

    #[test]
    fn open_names_the_file_that_is_not_a_database() {
        let dir = TempDir::new("db-junk");
        fs::create_dir_all(&dir.0).unwrap();
        let path = dir.0.join("problems.db");
        let junk = "this is not an SQLite file, just some text ".repeat(50);
        fs::write(&path, &junk).unwrap();

        let err = open(&path).unwrap_err();
        assert!(
            matches!(&err, Error::Open { path: p, .. } if *p == path),
            "{err:?}"
        );
        let message = err.to_string();
        assert!(
            message.starts_with("cannot open the database "),
            "{message}"
        );
        assert!(message.contains(&*path.to_string_lossy()), "{message}");
        assert!(err.source().is_some(), "the cause is kept");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            junk,
            "the file was not touched"
        );
    }

    #[test]
    fn open_fails_on_a_directory() {
        let dir = TempDir::new("db-dir");
        fs::create_dir_all(&dir.0).unwrap();
        let err = open(&dir.0).unwrap_err();
        assert!(matches!(err, Error::Open { .. }), "{err:?}");
    }

    #[test]
    fn expect_changed_is_not_found_only_for_zero_rows() {
        assert!(expect_changed(1, Entity::Note).is_ok());
        assert!(expect_changed(3, Entity::Note).is_ok());
        assert!(matches!(
            expect_changed(0, Entity::Note),
            Err(Error::NotFound {
                entity: Entity::Note
            })
        ));
    }

    #[test]
    fn schema_can_be_applied_twice() {
        // What happens on every startup with an existing database.
        let conn = open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
    }
}
