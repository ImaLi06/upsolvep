//! Notes: CRUD and their links to topics (`note_topic`) and problems
//! (`note_problem`).
//!
//! Notes are independent: deleting a linked problem or topic only deletes the
//! link (ON DELETE CASCADE on the link tables). An empty title is rejected by
//! the schema with a constraint error, and so is a link to an unknown topic or
//! problem.
//!
//! Timestamps come from SQLite's clock (`unixepoch()`, Unix seconds).

use std::marker::PhantomData;

use jiff::Timestamp;
use rusqlite::{Connection, Row, params};

use super::expect_changed;
use super::links::Links;
use crate::error::{Entity, Error, Result};
use crate::model::{Id, IdSet, Note, NoteFields, Problem, Topic};

const TOPICS: Links<Note, Topic> = Links {
    insert_sql: "INSERT INTO note_topic (note_id, topic_id) VALUES (?1, ?2)",
    load_sql: "SELECT topic_id FROM note_topic WHERE note_id = ?1 ORDER BY rowid",
    load_all_sql: "SELECT note_id, topic_id FROM note_topic ORDER BY rowid",
    delete_sql: "DELETE FROM note_topic WHERE note_id = ?1",
    entities: PhantomData,
};

const PROBLEMS: Links<Note, Problem> = Links {
    insert_sql: "INSERT INTO note_problem (note_id, problem_id) VALUES (?1, ?2)",
    load_sql: "SELECT problem_id FROM note_problem WHERE note_id = ?1 ORDER BY rowid",
    load_all_sql: "SELECT note_id, problem_id FROM note_problem ORDER BY rowid",
    delete_sql: "DELETE FROM note_problem WHERE note_id = ?1",
    entities: PhantomData,
};

/// Columns read by `read_row`, in this order.
const COLUMNS: &str = "id, title, body, created_at, updated_at";

/// A note from a row of `SELECT COLUMNS`, without its links yet.
fn read_row(row: &Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: row.get(0)?,
        created_at: timestamp(row, 3)?,
        updated_at: timestamp(row, 4)?,
        fields: NoteFields {
            title: row.get(1)?,
            body: row.get(2)?,
            topic_ids: IdSet::new(),
            problem_ids: IdSet::new(),
        },
    })
}

/// Column `i` (Unix seconds) as a `Timestamp`. A value out of jiff's range
/// (years -9999 to 9999) is an error, not a wrong date: the same error as an
/// out-of-range colour or filter status.
///
/// A function rather than `FromSql`: both the trait and `Timestamp` come from
/// other crates, so Rust does not allow implementing one for the other here.
fn timestamp(row: &Row, i: usize) -> rusqlite::Result<Timestamp> {
    let secs: i64 = row.get(i)?;
    Timestamp::from_second(secs).map_err(|_| rusqlite::Error::IntegralValueOutOfRange(i, secs))
}

/// Insert a note with fields `n` and its links, all or nothing. Both
/// timestamps become "now". Returns the new id.
///
/// # Errors
///
/// - `Error::EmptyField` if the title is empty.
/// - `Error::InvalidLink` if a linked topic or problem does not exist.
/// - `Error::Db` for any other database failure.
pub fn create(conn: &mut Connection, n: &NoteFields) -> Result<Id<Note>> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO note (title, body, created_at, updated_at)
         VALUES (?1, ?2, unixepoch(), unixepoch())",
        params![n.title, n.body],
    )
    .map_err(Error::on(Entity::Note))?;
    let id = Id::new(tx.last_insert_rowid());
    TOPICS
        .insert(&tx, id, &n.topic_ids)
        .map_err(Error::on(Entity::Note))?;
    PROBLEMS
        .insert(&tx, id, &n.problem_ids)
        .map_err(Error::on(Entity::Note))?;
    tx.commit()?;
    Ok(id)
}

/// Note `id` with its links.
///
/// Only tests use it: the app finds a note in the list it has loaded.
///
/// # Errors
///
/// - `Error::NotFound` if no note has id `id`.
/// - `Error::Db` for any other database failure, e.g. a stored time out
///   of range.
#[cfg(test)]
pub fn get(conn: &Connection, id: Id<Note>) -> Result<Note> {
    // Imported here: outside tests nothing else in this file uses it.
    use rusqlite::OptionalExtension;

    let mut n = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM note WHERE id = ?1"),
            [id],
            read_row,
        )
        .optional()?
        .ok_or(Error::NotFound {
            entity: Entity::Note,
        })?;
    n.fields.topic_ids = TOPICS.load(conn, n.id)?;
    n.fields.problem_ids = PROBLEMS.load(conn, n.id)?;
    Ok(n)
}

/// Every note with its links, most recently edited first.
///
/// # Errors
///
/// `Error::Db` if a query fails or a stored time is out of range.
pub fn load(conn: &Connection) -> Result<Vec<Note>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM note ORDER BY updated_at DESC, id DESC"
    ))?;
    let mut notes = st
        .query_map([], read_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut topics = TOPICS.load_all(conn)?;
    let mut problems = PROBLEMS.load_all(conn)?;
    for n in &mut notes {
        // No entry: a note without links of that kind.
        n.fields.topic_ids = topics.remove(&n.id).unwrap_or_default();
        n.fields.problem_ids = problems.remove(&n.id).unwrap_or_default();
    }
    Ok(notes)
}

/// Overwrite note `id` with the title, body and links of `n`, all or
/// nothing. `updated_at` becomes "now"; `created_at` is kept.
///
/// Takes the id and the fields, not a whole `Note`: its timestamps are set
/// by the database, so the caller has nothing to say about them.
///
/// # Errors
///
/// - `Error::NotFound` if no note has id `id`.
/// - `Error::EmptyField` if the title is empty.
/// - `Error::InvalidLink` if a linked topic or problem does not exist.
/// - `Error::Db` for any other database failure.
pub fn update(conn: &mut Connection, id: Id<Note>, n: &NoteFields) -> Result<()> {
    let tx = conn.transaction()?;
    let changed = tx
        .execute(
            "UPDATE note SET title = ?1, body = ?2, updated_at = unixepoch() WHERE id = ?3",
            params![n.title, n.body, id],
        )
        .map_err(Error::on(Entity::Note))?;
    expect_changed(changed, Entity::Note)?;
    TOPICS
        .replace(&tx, id, &n.topic_ids)
        .map_err(Error::on(Entity::Note))?;
    PROBLEMS
        .replace(&tx, id, &n.problem_ids)
        .map_err(Error::on(Entity::Note))?;
    tx.commit()?;
    Ok(())
}

/// Delete note `id`; its links go with it (ON DELETE CASCADE). The linked
/// problems and topics are not touched.
///
/// # Errors
///
/// - `Error::NotFound` if no note has id `id`.
/// - `Error::Db` for any other database failure.
pub fn delete(conn: &Connection, id: Id<Note>) -> Result<()> {
    let changed = conn.execute("DELETE FROM note WHERE id = ?1", [id])?;
    expect_changed(changed, Entity::Note)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::db::testing::{query_id, query_int, unknown};
    use crate::model::ProblemFields;

    /// A database with one problem, plus seeded topic ids.
    struct Setup {
        conn: Connection,
        problem: Id<Problem>,
        topic_a: Id<Topic>,
        topic_b: Id<Topic>,
    }

    fn setup() -> Setup {
        let conn = open_in_memory().unwrap();
        conn.execute(
            "INSERT INTO problem (name, url, platform_id)
             VALUES ('Two Sum', '', (SELECT min(id) FROM platform))",
            [],
        )
        .unwrap();
        let problem = Id::new(conn.last_insert_rowid());
        let topic_a = query_id(&conn, "SELECT min(id) FROM topic");
        let topic_b = query_id(&conn, "SELECT max(id) FROM topic");
        Setup {
            conn,
            problem,
            topic_a,
            topic_b,
        }
    }

    impl Setup {
        /// A note linked to topics b, a (in that order) and to the problem.
        fn linked_note(&self, title: &str) -> NoteFields {
            NoteFields {
                title: title.into(),
                body: "Range sum: $\\sum_{i=l}^{r} a_i$".into(),
                topic_ids: [self.topic_b, self.topic_a].into_iter().collect(),
                problem_ids: [self.problem].into_iter().collect(),
            }
        }

        /// Store `linked_note(title)` and return its id. (Built first: the
        /// note borrows `self`, and `create` needs `self.conn` mutably.)
        fn create_linked(&mut self, title: &str) -> Id<Note> {
            let n = self.linked_note(title);
            create(&mut self.conn, &n).unwrap()
        }

        fn count(&self, table: &str) -> i64 {
            query_int(&self.conn, &format!("SELECT count(*) FROM {table}"))
        }

        fn now(&self) -> i64 {
            query_int(&self.conn, "SELECT unixepoch()")
        }
    }

    fn ids<T>(s: &IdSet<T>) -> Vec<Id<T>> {
        s.iter().collect()
    }

    #[test]
    fn get_missing() {
        let s = setup();
        assert!(matches!(
            get(&s.conn, unknown()),
            Err(Error::NotFound {
                entity: Entity::Note
            })
        ));
    }

    #[test]
    fn create_and_get() {
        let mut s = setup();
        let n = s.linked_note("Segment tree");
        let id = create(&mut s.conn, &n).unwrap();

        let got = get(&s.conn, id).unwrap();
        assert_eq!(got.id, id);
        assert_eq!(got.fields.title, "Segment tree");
        assert_eq!(
            got.fields.body, n.body,
            "Markdown and LaTeX stored as typed"
        );
        assert_eq!(
            ids(&got.fields.topic_ids),
            [s.topic_b, s.topic_a],
            "order kept"
        );
        assert_eq!(ids(&got.fields.problem_ids), [s.problem]);
        assert_eq!(got.created_at, got.updated_at);
        assert!(
            (s.now() - got.created_at.as_second()).abs() <= 1,
            "timestamps are now"
        );
    }

    #[test]
    fn a_note_needs_no_links() {
        let mut s = setup();
        let n = NoteFields {
            title: "Loose idea".into(),
            ..NoteFields::default()
        };
        let id = create(&mut s.conn, &n).unwrap();
        let got = get(&s.conn, id).unwrap();
        assert!(
            got.fields.body.is_empty()
                && got.fields.topic_ids.is_empty()
                && got.fields.problem_ids.is_empty()
        );
    }

    #[test]
    fn create_rejects_invalid_all_or_nothing() {
        let mut s = setup();
        let mut no_title = s.linked_note("");
        no_title.title = String::new();
        let mut bad_topic = s.linked_note("Bad topic");
        bad_topic.topic_ids.insert(unknown());
        let mut bad_problem = s.linked_note("Bad problem");
        bad_problem.problem_ids.insert(unknown());

        let err = create(&mut s.conn, &no_title).unwrap_err();
        assert!(
            matches!(
                err,
                Error::EmptyField {
                    entity: Entity::Note,
                    ..
                }
            ),
            "{err:?}"
        );
        for bad in [bad_topic, bad_problem] {
            let err = create(&mut s.conn, &bad).unwrap_err();
            assert!(
                matches!(
                    err,
                    Error::InvalidLink {
                        entity: Entity::Note,
                        ..
                    }
                ),
                "{}: {err:?}",
                bad.title
            );
        }
        assert_eq!(s.count("note"), 0);
        assert_eq!(s.count("note_topic") + s.count("note_problem"), 0);
        assert!(s.conn.is_autocommit(), "no transaction left open");
    }

    #[test]
    fn update_replaces_content_and_links() {
        let mut s = setup();
        let id = s.create_linked("Old");
        // Pretend it was created long ago, to see updated_at move.
        s.conn
            .execute("UPDATE note SET created_at = 1000, updated_at = 1000", [])
            .unwrap();

        let mut n = get(&s.conn, id).unwrap();
        n.fields.title = "New".into();
        n.fields.body = "# Lazy propagation".into();
        n.fields.topic_ids.remove(s.topic_b);
        n.fields.problem_ids = IdSet::new();
        update(&mut s.conn, id, &n.fields).unwrap();

        let got = get(&s.conn, id).unwrap();
        assert_eq!(
            (got.fields.title.as_str(), got.fields.body.as_str()),
            ("New", "# Lazy propagation")
        );
        assert_eq!(ids(&got.fields.topic_ids), [s.topic_a]);
        assert!(got.fields.problem_ids.is_empty());
        assert_eq!(got.created_at.as_second(), 1000, "created_at is kept");
        assert!(got.updated_at.as_second() > 1000, "updated_at is now");
    }

    #[test]
    fn update_missing_and_update_is_atomic() {
        let mut s = setup();
        let ghost = NoteFields {
            title: "Ghost".into(),
            topic_ids: [s.topic_a].into_iter().collect(),
            ..NoteFields::default()
        };
        assert!(matches!(
            update(&mut s.conn, unknown(), &ghost),
            Err(Error::NotFound {
                entity: Entity::Note
            })
        ));
        assert_eq!(s.count("note_topic"), 0, "no orphan links");

        let id = s.create_linked("Original");
        let mut n = get(&s.conn, id).unwrap();
        n.fields.title = "Changed".into();
        n.fields.problem_ids.insert(unknown());
        let err = update(&mut s.conn, id, &n.fields).unwrap_err();
        assert!(
            matches!(
                err,
                Error::InvalidLink {
                    entity: Entity::Note,
                    ..
                }
            ),
            "{err:?}"
        );

        let got = get(&s.conn, id).unwrap();
        assert_eq!(got.fields.title, "Original");
        assert_eq!(ids(&got.fields.problem_ids), [s.problem]);
        assert!(s.conn.is_autocommit());
    }

    #[test]
    fn delete_removes_links_but_not_problems_or_topics() {
        let mut s = setup();
        let id = s.create_linked("To delete");
        let topics = s.count("topic");

        delete(&s.conn, id).unwrap();
        assert!(matches!(
            get(&s.conn, id),
            Err(Error::NotFound {
                entity: Entity::Note
            })
        ));
        assert_eq!(s.count("note_topic") + s.count("note_problem"), 0);
        assert_eq!((s.count("problem"), s.count("topic")), (1, topics));
        assert!(matches!(
            delete(&s.conn, id),
            Err(Error::NotFound {
                entity: Entity::Note
            })
        ));
    }

    #[test]
    fn notes_outlive_deleted_problems_and_topics() {
        let mut s = setup();
        let id = s.create_linked("Survivor");

        crate::db::problem::delete(&s.conn, s.problem).unwrap();
        s.conn
            .execute("DELETE FROM topic WHERE id = ?1", [s.topic_b])
            .unwrap();

        let got = get(&s.conn, id).unwrap();
        assert_eq!(got.fields.title, "Survivor", "the note is still there");
        assert!(got.fields.problem_ids.is_empty(), "only the link went away");
        assert_eq!(ids(&got.fields.topic_ids), [s.topic_a]);
    }

    #[test]
    fn load_most_recent_first() {
        let mut s = setup();
        let note = |title: &str| NoteFields {
            title: title.into(),
            ..NoteFields::default()
        };
        let old = create(&mut s.conn, &note("Old")).unwrap();
        let new = create(&mut s.conn, &note("New")).unwrap();
        let mid = s.create_linked("Mid");
        for (id, t) in [(old, 100), (new, 300), (mid, 200)] {
            s.conn
                .execute(
                    "UPDATE note SET updated_at = ?1 WHERE id = ?2",
                    params![t, id],
                )
                .unwrap();
        }

        let list = load(&s.conn).unwrap();
        let titles: Vec<_> = list.iter().map(|n| n.fields.title.as_str()).collect();
        assert_eq!(titles, ["New", "Mid", "Old"]);
        assert_eq!(list[1].fields.topic_ids.len(), 2, "links are loaded");
        assert!(load(&open_in_memory().unwrap()).unwrap().is_empty());
    }

    #[test]
    fn load_gives_each_note_its_own_links_in_order() {
        let mut s = setup();
        let platform = query_id(&s.conn, "SELECT min(id) FROM platform");
        let other = ProblemFields::named("Other", platform);
        let other = crate::db::problem::create(&mut s.conn, &other).unwrap();

        // Topics b, a and problems other, first: not in id order.
        let mut both = s.linked_note("Both");
        both.problem_ids = [other, s.problem].into_iter().collect();
        let mut only_topic = s.linked_note("Only topic");
        only_topic.topic_ids = [s.topic_a].into_iter().collect();
        only_topic.problem_ids = IdSet::new();
        let mut only_problem = s.linked_note("Only problem");
        only_problem.topic_ids = IdSet::new();
        let none = NoteFields {
            title: "None".into(),
            ..NoteFields::default()
        };
        let notes = [both, only_topic, only_problem, none];
        let note_ids = notes.each_ref().map(|n| create(&mut s.conn, n).unwrap());

        let list = load(&s.conn).unwrap();
        assert_eq!(list.len(), notes.len());
        for (id, expected) in note_ids.into_iter().zip(&notes) {
            let got = &list.iter().find(|n| n.id == id).unwrap().fields;
            let title = &expected.title;
            assert_eq!(ids(&got.topic_ids), ids(&expected.topic_ids), "{title}");
            assert_eq!(ids(&got.problem_ids), ids(&expected.problem_ids), "{title}");
        }
    }

    #[test]
    fn timestamp_out_of_range_is_an_error() {
        // About 285 000 years from now: past what jiff can hold.
        const FAR: i64 = 9_000_000_000_000;
        for (column, index) in [("created_at", 3), ("updated_at", 4)] {
            let mut s = setup();
            s.create_linked("Far future");
            s.conn
                .execute(&format!("UPDATE note SET {column} = ?1"), [FAR])
                .unwrap();
            let err = load(&s.conn).unwrap_err();
            assert!(
                matches!(
                    &err,
                    Error::Db(rusqlite::Error::IntegralValueOutOfRange(i, FAR)) if *i == index
                ),
                "{column}: {err:?}"
            );
        }
    }
}
