//! Junction tables: rows that link one owner (a problem, a filter) to a set
//! of ids (topics, categories).

use std::collections::HashMap;
use std::marker::PhantomData;

use rusqlite::{Connection, params};

use crate::error::Result;
use crate::model::{Id, IdSet};

/// The SQL of one junction table, linking an `Owner` to `Linked` items. In
/// every statement but `load_all_sql`, which has no parameters, `?1` is the
/// owner id; in `insert_sql`, `?2` is the linked id.
pub struct Links<Owner, Linked> {
    /// Adds one link.
    pub insert_sql: &'static str,
    /// Must `ORDER BY rowid`, so ids come back in insertion order.
    pub load_sql: &'static str,
    /// The owner id and the linked id of every link, in that order. Must
    /// `ORDER BY rowid`, like `load_sql`.
    pub load_all_sql: &'static str,
    /// Removes every link of the owner.
    pub delete_sql: &'static str,
    /// Ties the SQL to its two entities, so the ids cannot be swapped.
    pub entities: PhantomData<fn() -> (Owner, Linked)>,
}

impl<Owner, Linked> Links<Owner, Linked> {
    /// Link `owner` to every id in `ids`, in their order.
    ///
    /// # Errors
    ///
    /// `Error::Db` if an insert fails, e.g. an id that does not exist. The
    /// caller maps it to a typed variant with `Error::on`.
    pub fn insert(&self, conn: &Connection, owner: Id<Owner>, ids: &IdSet<Linked>) -> Result<()> {
        // prepare_cached: the statement is compiled once per connection and
        // reused on later calls.
        let mut st = conn.prepare_cached(self.insert_sql)?;
        for id in ids.iter() {
            st.execute(params![owner, id])?;
        }
        Ok(())
    }

    /// The ids linked to `owner`, in insertion order.
    ///
    /// # Errors
    ///
    /// `Error::Db` if the query fails.
    pub fn load(&self, conn: &Connection, owner: Id<Owner>) -> Result<IdSet<Linked>> {
        let mut st = conn.prepare_cached(self.load_sql)?;
        let ids = st
            .query_map([owner], |row| row.get(0))?
            .collect::<rusqlite::Result<IdSet<Linked>>>()?;
        Ok(ids)
    }

    /// The linked ids of every owner, each set in insertion order. An owner
    /// without links has no entry.
    ///
    /// For lists: one query for all of them instead of one per owner.
    ///
    /// # Errors
    ///
    /// `Error::Db` if the query fails.
    pub fn load_all(&self, conn: &Connection) -> Result<HashMap<Id<Owner>, IdSet<Linked>>> {
        let mut st = conn.prepare_cached(self.load_all_sql)?;
        let mut rows = st.query([])?;
        let mut links: HashMap<_, IdSet<Linked>> = HashMap::new();
        while let Some(row) = rows.next()? {
            links.entry(row.get(0)?).or_default().insert(row.get(1)?);
        }
        Ok(links)
    }

    /// Replace the links of `owner` with `ids`: delete the old rows, insert
    /// the new ones. Run it inside a transaction.
    ///
    /// # Errors
    ///
    /// `Error::Db` if a statement fails, e.g. an id that does not exist. The
    /// caller maps it to a typed variant with `Error::on`.
    pub fn replace(&self, conn: &Connection, owner: Id<Owner>, ids: &IdSet<Linked>) -> Result<()> {
        conn.prepare_cached(self.delete_sql)?.execute([owner])?;
        self.insert(conn, owner, ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::db::testing::{query_id, query_int, unknown};
    use crate::error::{Entity, Error};
    use crate::model::{Problem, ProblemFields, Topic};

    /// The problem → topic links: a copy of `TOPICS` in `db/problem.rs`,
    /// which is private. Keep the two in sync.
    const TOPICS: Links<Problem, Topic> = Links {
        insert_sql: "INSERT INTO problem_topic (problem_id, topic_id) VALUES (?1, ?2)",
        load_sql: "SELECT topic_id FROM problem_topic WHERE problem_id = ?1 ORDER BY rowid",
        load_all_sql: "SELECT problem_id, topic_id FROM problem_topic ORDER BY rowid",
        delete_sql: "DELETE FROM problem_topic WHERE problem_id = ?1",
        entities: PhantomData,
    };

    /// A database with two problems (owners) and three seeded topic ids.
    struct Setup {
        conn: Connection,
        owner_a: Id<Problem>,
        owner_b: Id<Problem>,
        topics: [Id<Topic>; 3],
    }

    fn setup() -> Setup {
        let mut conn = open_in_memory().unwrap();
        let platform = query_id(&conn, "SELECT min(id) FROM platform");
        let mut create = |name: &str| {
            let p = ProblemFields::named(name, platform);
            crate::db::problem::create(&mut conn, &p).unwrap()
        };
        let (owner_a, owner_b) = (create("A"), create("B"));
        let ids: Vec<Id<Topic>> = conn
            .prepare("SELECT id FROM topic ORDER BY id LIMIT 3")
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<rusqlite::Result<_>>()
            .unwrap();
        Setup {
            conn,
            owner_a,
            owner_b,
            topics: [ids[0], ids[1], ids[2]],
        }
    }

    fn ids(list: &[Id<Topic>]) -> IdSet<Topic> {
        list.iter().copied().collect()
    }

    fn count(conn: &Connection) -> i64 {
        query_int(conn, "SELECT count(*) FROM problem_topic")
    }

    #[test]
    fn load_returns_ids_in_insertion_order() {
        let s = setup();
        let [t1, t2, t3] = s.topics;
        TOPICS
            .insert(&s.conn, s.owner_a, &ids(&[t3, t1, t2]))
            .unwrap();
        let loaded: Vec<Id<Topic>> = TOPICS.load(&s.conn, s.owner_a).unwrap().iter().collect();
        assert_eq!(loaded, vec![t3, t1, t2]);
    }

    #[test]
    fn load_without_links_is_empty() {
        let s = setup();
        assert!(TOPICS.load(&s.conn, s.owner_a).unwrap().is_empty());
    }

    #[test]
    fn load_all_groups_ids_by_owner_in_insertion_order() {
        let s = setup();
        let [t1, t2, t3] = s.topics;
        // Interleaved, so the rows of one owner are not together.
        TOPICS.insert(&s.conn, s.owner_a, &ids(&[t3])).unwrap();
        TOPICS.insert(&s.conn, s.owner_b, &ids(&[t2])).unwrap();
        TOPICS.insert(&s.conn, s.owner_a, &ids(&[t1])).unwrap();

        let all = TOPICS.load_all(&s.conn).unwrap();
        let linked_to = |owner| all[&owner].iter().collect::<Vec<_>>();
        assert_eq!(all.len(), 2);
        assert_eq!(linked_to(s.owner_a), [t3, t1]);
        assert_eq!(linked_to(s.owner_b), [t2]);
    }

    #[test]
    fn load_all_has_no_entry_for_an_owner_without_links() {
        let s = setup();
        assert!(TOPICS.load_all(&s.conn).unwrap().is_empty());

        TOPICS.insert(&s.conn, s.owner_a, &ids(&s.topics)).unwrap();
        let all = TOPICS.load_all(&s.conn).unwrap();
        assert!(all.contains_key(&s.owner_a));
        assert!(!all.contains_key(&s.owner_b));
    }

    #[test]
    fn replace_swaps_old_links_for_new() {
        let s = setup();
        let [t1, t2, t3] = s.topics;
        TOPICS.insert(&s.conn, s.owner_a, &ids(&[t1, t2])).unwrap();
        TOPICS.replace(&s.conn, s.owner_a, &ids(&[t3, t1])).unwrap();
        let loaded: Vec<Id<Topic>> = TOPICS.load(&s.conn, s.owner_a).unwrap().iter().collect();
        assert_eq!(loaded, vec![t3, t1]);
        assert_eq!(count(&s.conn), 2);
    }

    #[test]
    fn replace_with_empty_set_removes_all() {
        let s = setup();
        TOPICS.insert(&s.conn, s.owner_a, &ids(&s.topics)).unwrap();
        TOPICS.replace(&s.conn, s.owner_a, &IdSet::new()).unwrap();
        assert!(TOPICS.load(&s.conn, s.owner_a).unwrap().is_empty());
        assert_eq!(count(&s.conn), 0);
    }

    #[test]
    fn links_belong_to_one_owner() {
        let s = setup();
        let [t1, t2, t3] = s.topics;
        TOPICS.insert(&s.conn, s.owner_a, &ids(&[t1, t2])).unwrap();
        TOPICS.insert(&s.conn, s.owner_b, &ids(&[t2, t3])).unwrap();
        TOPICS.replace(&s.conn, s.owner_a, &ids(&[t3])).unwrap();
        assert_eq!(TOPICS.load(&s.conn, s.owner_a).unwrap(), ids(&[t3]));
        assert_eq!(TOPICS.load(&s.conn, s.owner_b).unwrap(), ids(&[t2, t3]));
    }

    #[test]
    fn insert_unknown_id_fails() {
        let s = setup();
        let unknown = unknown();
        // A raw `Db` error: the caller names the entity with `Error::on`.
        let err = TOPICS
            .insert(&s.conn, s.owner_a, &ids(&[unknown]))
            .unwrap_err();
        assert!(matches!(err, Error::Db(_)), "{err:?}");
        let err = Error::on(Entity::Problem)(err);
        assert!(
            matches!(
                err,
                Error::InvalidLink {
                    entity: Entity::Problem,
                    ..
                }
            ),
            "{err:?}"
        );
        assert_eq!(count(&s.conn), 0);
    }

    #[test]
    fn failed_replace_in_transaction_keeps_old_links() {
        let mut s = setup();
        let [t1, t2, t3] = s.topics;
        TOPICS.insert(&s.conn, s.owner_a, &ids(&[t1, t2])).unwrap();
        let unknown = unknown();

        let tx = s.conn.transaction().unwrap();
        // Fails on the second id, after the delete and the first insert.
        assert!(
            TOPICS
                .replace(&tx, s.owner_a, &ids(&[t3, unknown]))
                .is_err()
        );
        drop(tx); // no commit: rolled back

        assert!(s.conn.is_autocommit());
        let loaded: Vec<Id<Topic>> = TOPICS.load(&s.conn, s.owner_a).unwrap().iter().collect();
        assert_eq!(loaded, vec![t1, t2]);
    }
}
