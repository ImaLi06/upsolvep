//! Database layer: opening the connection, schema, seed data and one
//! repository per entity.
//!
//! Each function runs one operation and knows nothing about the screen.
//! Depends on `model`.

// The repositories: one module per entity. Nothing calls them until the
// app layer (step 4), hence the temporary allow.
#[allow(dead_code)]
pub mod catalog;
#[allow(dead_code)]
pub mod contest;
#[allow(dead_code)]
pub mod filter;
#[allow(dead_code)]
pub mod problem;

mod links;
mod seed;

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

use crate::error::Result;

/// Wait this long for a lock held by another process before failing.
const BUSY_TIMEOUT: Duration = Duration::from_secs(2);

/// Tables and indexes, embedded in the binary at compile time.
const SCHEMA: &str = include_str!("schema.sql");

/// Open (or create) the database at `path`: foreign keys on, missing tables
/// created, seed data applied.
pub fn open(path: &Path) -> Result<Connection> {
    init(Connection::open(path)?)
}

/// A fresh in-memory database with schema and seed, for tests.
#[cfg(test)]
pub fn open_in_memory() -> Result<Connection> {
    init(Connection::open_in_memory()?)
}

fn init(mut conn: Connection) -> Result<Connection> {
    conn.busy_timeout(BUSY_TIMEOUT)?;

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
    use rusqlite::{Connection, ErrorCode};

    use crate::error::Error;

    /// Run a query that returns one integer (e.g. `SELECT count(*) ...`).
    pub fn query_int(conn: &Connection, sql: &str) -> i64 {
        conn.query_row(sql, [], |row| row.get(0)).unwrap()
    }

    /// True if the schema rejected the data (CHECK, NOT NULL, UNIQUE or a
    /// foreign key): what C returned as SQLITE_CONSTRAINT.
    pub fn is_constraint(e: &Error) -> bool {
        matches!(
            e,
            Error::Db(rusqlite::Error::SqliteFailure(f, _))
                if f.code == ErrorCode::ConstraintViolation
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn schema_can_be_applied_twice() {
        // What happens on every startup with an existing database.
        let conn = open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
    }
}
