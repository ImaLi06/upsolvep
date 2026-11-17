//! Junction tables: rows that link one owner (a problem, a filter) to a set
//! of ids (topics, categories).

use rusqlite::{Connection, params};

use crate::error::Result;
use crate::model::IdSet;

/// The SQL of one junction table. In every statement `?1` is the owner id;
/// in `insert_sql`, `?2` is the linked id.
pub struct Links {
    pub insert_sql: &'static str,
    /// Must `ORDER BY rowid`, so ids come back in insertion order.
    pub load_sql: &'static str,
    pub delete_sql: &'static str,
}

impl Links {
    /// Link `owner` to every id in `ids`, in their order.
    pub fn insert(&self, conn: &Connection, owner: i64, ids: &IdSet) -> Result<()> {
        // prepare_cached: the statement is compiled once per connection and
        // reused on later calls (load runs once per problem in a list).
        let mut st = conn.prepare_cached(self.insert_sql)?;
        for id in ids.iter() {
            st.execute(params![owner, id])?;
        }
        Ok(())
    }

    /// The ids linked to `owner`, in insertion order.
    pub fn load(&self, conn: &Connection, owner: i64) -> Result<IdSet> {
        let mut st = conn.prepare_cached(self.load_sql)?;
        let ids = st
            .query_map([owner], |row| row.get(0))?
            .collect::<rusqlite::Result<IdSet>>()?;
        Ok(ids)
    }

    /// Replace the links of `owner` with `ids`: delete the old rows, insert
    /// the new ones. Run it inside a transaction.
    pub fn replace(&self, conn: &Connection, owner: i64, ids: &IdSet) -> Result<()> {
        conn.prepare_cached(self.delete_sql)?.execute([owner])?;
        self.insert(conn, owner, ids)
    }
}
