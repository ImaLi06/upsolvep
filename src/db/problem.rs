//! Problems: CRUD, their topics (`problem_topic`) and the filtered list.
//!
//! Invalid data (empty name, unknown platform / contest / topic) is rejected
//! by the schema with a constraint error.

use std::collections::HashMap;
use std::marker::PhantomData;

use rusqlite::{Connection, Row, params, params_from_iter};

use super::expect_changed;
use super::links::Links;
use crate::error::{Entity, Error, Result};
use crate::model::{FilterStatus, Id, Problem, ProblemFields, Selection, Topic};

/// problem_topic is a rowid table, so rowid follows insertion order.
const TOPICS: Links<Problem, Topic> = Links {
    insert_sql: "INSERT INTO problem_topic (problem_id, topic_id) VALUES (?1, ?2)",
    load_sql: "SELECT topic_id FROM problem_topic WHERE problem_id = ?1 ORDER BY rowid",
    load_all_sql: "SELECT problem_id, topic_id FROM problem_topic ORDER BY rowid",
    delete_sql: "DELETE FROM problem_topic WHERE problem_id = ?1",
    entities: PhantomData,
};

/// Columns read by `read_row`, in this order.
const COLUMNS: &str = "p.id, p.name, p.url, p.platform_id, p.contest_id, p.solved";

/// A problem from a row of `SELECT COLUMNS`, without its topics yet.
fn read_row(row: &Row) -> rusqlite::Result<Problem> {
    Ok(Problem {
        id: row.get(0)?,
        fields: ProblemFields {
            name: row.get(1)?,
            url: row.get(2)?,
            platform_id: row.get(3)?,
            contest_id: row.get(4)?, // NULL -> None
            solved: row.get(5)?,     // 0 / 1 -> bool
            topic_ids: Default::default(),
        },
    })
}

/// Insert a problem with fields `p` and its topics, all or nothing. Returns
/// the new id.
///
/// # Errors
///
/// - `Error::EmptyField` if the name is empty.
/// - `Error::InvalidLink` if the platform, contest or a topic does not exist.
/// - `Error::Db` for any other database failure.
pub fn create(conn: &mut Connection, p: &ProblemFields) -> Result<Id<Problem>> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO problem (name, url, platform_id, contest_id, solved)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![p.name, p.url, p.platform_id, p.contest_id, p.solved],
    )
    .map_err(Error::on(Entity::Problem))?;
    let id = Id::new(tx.last_insert_rowid());
    // If a topic fails, `?` returns before commit(): the row is undone too.
    TOPICS
        .insert(&tx, id, &p.topic_ids)
        .map_err(Error::on(Entity::Problem))?;
    tx.commit()?;
    Ok(id)
}

/// The name of every problem by id, whatever the active filter (notes show
/// the names of the problems they link to).
///
/// # Errors
///
/// `Error::Db` if the query fails.
pub fn load_names(conn: &Connection) -> Result<HashMap<Id<Problem>, String>> {
    let mut st = conn.prepare_cached("SELECT id, name FROM problem")?;
    let names = st
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?;
    Ok(names)
}

/// Problem `id` with its topics.
///
/// Only tests use it: the app finds a problem in the list it has loaded.
///
/// # Errors
///
/// - `Error::NotFound` if no problem has id `id`.
/// - `Error::Db` for any other database failure.
#[cfg(test)]
pub fn get(conn: &Connection, id: Id<Problem>) -> Result<Problem> {
    // Imported here: outside tests nothing else in this file uses it.
    use rusqlite::OptionalExtension;

    let mut p = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM problem p WHERE p.id = ?1"),
            [id],
            read_row,
        )
        .optional()?
        .ok_or(Error::NotFound {
            entity: Entity::Problem,
        })?;
    p.fields.topic_ids = TOPICS.load(conn, p.id)?;
    Ok(p)
}

/// Every problem that matches `selection` (see `Selection` for the rules), each with
/// its topics, ordered by name.
///
/// # Errors
///
/// `Error::Db` if a query fails.
pub fn load(conn: &Connection, selection: &Selection) -> Result<Vec<Problem>> {
    let (sql, values) = load_query(selection);
    // Not prepare_cached: the text changes with the status and the number of
    // ticked topics and categories, so each filter would add its own entry
    // and push the other queries out of the cache.
    let mut st = conn.prepare(&sql)?;
    let mut problems = st
        .query_map(params_from_iter(values), read_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    // The links of every problem, even those the filter hides: simpler than
    // repeating its conditions here, and the table is small.
    let mut topics = TOPICS.load_all(conn)?;
    for p in &mut problems {
        // No entry: a problem without topics.
        p.fields.topic_ids = topics.remove(&p.id).unwrap_or_default();
    }
    Ok(problems)
}

/// The SELECT for `selection` and the values for its `?` placeholders, in order.
/// Only the conditions that apply are added. Building both together keeps
/// them in sync.
fn load_query(selection: &Selection) -> (String, Vec<i64>) {
    let mut sql = format!("SELECT {COLUMNS} FROM problem p WHERE 1");
    let mut values = Vec::new();

    if selection.status != FilterStatus::All {
        sql.push_str(" AND p.solved = ?");
        values.push(i64::from(selection.status == FilterStatus::Solved));
    }

    if selection.has_ticks() {
        // Any selected topic OR any topic inside a selected category.
        let mut any_of = Vec::new();
        if !selection.topic_ids.is_empty() {
            any_of.push(format!(
                "pt.topic_id IN ({})",
                placeholders(selection.topic_ids.len())
            ));
            values.extend(selection.topic_ids.iter().map(Id::get));
        }
        if !selection.category_ids.is_empty() {
            any_of.push(format!(
                "t.category_id IN ({})",
                placeholders(selection.category_ids.len())
            ));
            values.extend(selection.category_ids.iter().map(Id::get));
        }
        // EXISTS, not JOIN: a problem matching twice must still appear once.
        sql.push_str(&format!(
            " AND EXISTS (SELECT 1 FROM problem_topic pt
                          JOIN topic t ON t.id = pt.topic_id
                          WHERE pt.problem_id = p.id AND ({}))",
            any_of.join(" OR ")
        ));
    }

    sql.push_str(" ORDER BY p.name COLLATE NOCASE, p.id");
    (sql, values)
}

/// `n` comma-separated `?` placeholders: "?, ?, ?".
fn placeholders(n: usize) -> String {
    vec!["?"; n].join(", ")
}

/// Overwrite problem `p.id` with every field of `p` and replace its topics
/// with `p`'s, all or nothing.
///
/// # Errors
///
/// - `Error::NotFound` if no problem has id `p.id`.
/// - `Error::EmptyField` if the name is empty.
/// - `Error::InvalidLink` if the platform, contest or a topic does not exist.
/// - `Error::Db` for any other database failure.
pub fn update(conn: &mut Connection, p: &Problem) -> Result<()> {
    let (id, p) = (p.id, &p.fields);
    let tx = conn.transaction()?;
    let changed = tx
        .execute(
            "UPDATE problem SET name = ?1, url = ?2, platform_id = ?3,
                            contest_id = ?4, solved = ?5
         WHERE id = ?6",
            params![p.name, p.url, p.platform_id, p.contest_id, p.solved, id],
        )
        .map_err(Error::on(Entity::Problem))?;
    expect_changed(changed, Entity::Problem)?; // tx dropped: nothing was written
    TOPICS
        .replace(&tx, id, &p.topic_ids)
        .map_err(Error::on(Entity::Problem))?;
    tx.commit()?;
    Ok(())
}

/// Mark problem `id` as solved / unsolved, touching nothing else.
///
/// # Errors
///
/// - `Error::NotFound` if no problem has id `id`.
/// - `Error::Db` for any other database failure.
pub fn set_solved(conn: &Connection, id: Id<Problem>, solved: bool) -> Result<()> {
    let changed = conn.execute(
        "UPDATE problem SET solved = ?1 WHERE id = ?2",
        params![solved, id],
    )?;
    expect_changed(changed, Entity::Problem)
}

/// Delete problem `id`; its topic links go with it (ON DELETE CASCADE).
///
/// # Errors
///
/// - `Error::NotFound` if no problem has id `id`.
/// - `Error::Db` for any other database failure.
pub fn delete(conn: &Connection, id: Id<Problem>) -> Result<()> {
    let changed = conn.execute("DELETE FROM problem WHERE id = ?1", [id])?;
    expect_changed(changed, Entity::Problem)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::db::testing::{query_id, query_int, unknown};
    use crate::model::{Category, IdSet, Platform};

    /// A database plus seeded ids to build valid problems with.
    struct Setup {
        conn: Connection,
        platform: Id<Platform>,
        topic_a: Id<Topic>,
        topic_b: Id<Topic>,
    }

    fn setup() -> Setup {
        let conn = open_in_memory().unwrap();
        let platform = query_id(&conn, "SELECT min(id) FROM platform");
        let topic_a = query_id(&conn, "SELECT min(id) FROM topic");
        let topic_b = query_id(&conn, "SELECT max(id) FROM topic");
        assert!(topic_b > topic_a, "the seed has two topics");
        Setup {
            conn,
            platform,
            topic_a,
            topic_b,
        }
    }

    impl Setup {
        /// A valid problem without contest or topics.
        fn problem(&self, name: &str) -> ProblemFields {
            ProblemFields {
                url: "https://example.com/problem".into(),
                ..ProblemFields::named(name, self.platform)
            }
        }

        /// Create a problem with topics a, b and return its id.
        fn create_with_topics(&mut self, name: &str) -> Id<Problem> {
            let mut p = self.problem(name);
            p.topic_ids = [self.topic_a, self.topic_b].into_iter().collect();
            create(&mut self.conn, &p).unwrap()
        }

        fn count(&self, table: &str) -> i64 {
            query_int(&self.conn, &format!("SELECT count(*) FROM {table}"))
        }
    }

    fn ids<T>(s: &IdSet<T>) -> Vec<Id<T>> {
        s.iter().collect()
    }

    #[test]
    fn names_of_every_problem() {
        let mut s = setup();
        assert!(load_names(&s.conn).unwrap().is_empty());
        let a = s.create_with_topics("A");
        let mut solved = s.problem("B");
        solved.solved = true;
        let b = create(&mut s.conn, &solved).unwrap();

        let names = load_names(&s.conn).unwrap();
        assert_eq!(names.len(), 2);
        assert_eq!(names[&a], "A");
        assert_eq!(names[&b], "B");
    }

    #[test]
    fn create_and_get() {
        let mut s = setup();
        let mut p = s.problem("Two Sum");
        p.solved = true;
        p.topic_ids = [s.topic_b, s.topic_a].into_iter().collect(); // order kept: b, a

        let id = create(&mut s.conn, &p).unwrap();

        let got = get(&s.conn, id).unwrap();
        assert_eq!(got.id, id);
        assert_eq!(got.fields.name, "Two Sum");
        assert_eq!(got.fields.url, p.url);
        assert_eq!(got.fields.platform_id, s.platform);
        assert_eq!(got.fields.contest_id, None);
        assert!(got.fields.solved);
        assert_eq!(ids(&got.fields.topic_ids), [s.topic_b, s.topic_a]);
    }

    #[test]
    fn with_contest() {
        let mut s = setup();
        s.conn
            .execute("INSERT INTO contest (name, year) VALUES ('ICPC', 2024)", [])
            .unwrap();
        let contest_id = Id::new(s.conn.last_insert_rowid());

        let mut p = s.problem("With contest");
        p.contest_id = Some(contest_id);
        let id = create(&mut s.conn, &p).unwrap();

        let got = get(&s.conn, id).unwrap();
        assert_eq!(got.fields.contest_id, Some(contest_id));
        assert!(got.fields.topic_ids.is_empty());
    }

    #[test]
    fn create_rejects_invalid() {
        let mut s = setup();
        let before = s.count("problem");

        let empty_name = s.problem("");
        let mut bad_platform = s.problem("Bad platform");
        bad_platform.platform_id = unknown();
        let mut bad_contest = s.problem("Bad contest");
        bad_contest.contest_id = Some(unknown());

        let err = create(&mut s.conn, &empty_name).unwrap_err();
        assert!(
            matches!(
                err,
                Error::EmptyField {
                    entity: Entity::Problem,
                    ..
                }
            ),
            "{err:?}"
        );
        for bad in [bad_platform, bad_contest] {
            let err = create(&mut s.conn, &bad).unwrap_err();
            assert!(
                matches!(
                    err,
                    Error::InvalidLink {
                        entity: Entity::Problem,
                        ..
                    }
                ),
                "{}: {err:?}",
                bad.name
            );
        }
        assert_eq!(s.count("problem"), before);
    }

    #[test]
    fn create_is_atomic() {
        // The problem row is valid but its second topic is not.
        let mut s = setup();
        let mut p = s.problem("Half valid");
        p.topic_ids = [s.topic_a, unknown()].into_iter().collect();

        let err = create(&mut s.conn, &p).unwrap_err();
        assert!(matches!(err, Error::InvalidLink { .. }), "{err:?}");
        assert_eq!(s.count("problem"), 0);
        assert_eq!(s.count("problem_topic"), 0);
        assert!(s.conn.is_autocommit(), "no transaction left open");
    }

    #[test]
    fn get_missing() {
        let s = setup();
        assert!(matches!(
            get(&s.conn, unknown()),
            Err(Error::NotFound {
                entity: Entity::Problem
            })
        ));
    }

    #[test]
    fn delete_cascades_to_topics() {
        let mut s = setup();
        let id = s.create_with_topics("To delete");
        assert_eq!(s.count("problem_topic"), 2);

        delete(&s.conn, id).unwrap();
        assert!(matches!(
            get(&s.conn, id),
            Err(Error::NotFound {
                entity: Entity::Problem
            })
        ));
        assert_eq!(s.count("problem_topic"), 0); // ON DELETE CASCADE
        assert!(matches!(
            delete(&s.conn, id),
            Err(Error::NotFound {
                entity: Entity::Problem
            })
        ));
    }

    #[test]
    fn update_replaces_fields_and_topics() {
        let mut s = setup();
        let id = s.create_with_topics("Before");

        // Edit the loaded copy, as the form does.
        let mut p = get(&s.conn, id).unwrap();
        p.fields.name = "After".into();
        p.fields.solved = true;
        p.fields.topic_ids.remove(s.topic_a); // topics: a, b -> b
        update(&mut s.conn, &p).unwrap();

        let mut got = get(&s.conn, id).unwrap();
        assert_eq!(got.fields.name, "After");
        assert!(got.fields.solved);
        assert_eq!(ids(&got.fields.topic_ids), [s.topic_b]);

        // Clearing every topic works too.
        got.fields.topic_ids = IdSet::new();
        update(&mut s.conn, &got).unwrap();
        assert!(get(&s.conn, id).unwrap().fields.topic_ids.is_empty());
    }

    #[test]
    fn update_missing() {
        let mut s = setup();
        let mut fields = s.problem("Ghost");
        fields.topic_ids = [s.topic_a].into_iter().collect();
        let p = Problem {
            id: unknown(),
            fields,
        };

        assert!(matches!(
            update(&mut s.conn, &p),
            Err(Error::NotFound {
                entity: Entity::Problem
            })
        ));
        assert_eq!(s.count("problem_topic"), 0, "no orphan links");
    }

    #[test]
    fn update_is_atomic() {
        let mut s = setup();
        let id = s.create_with_topics("Original");

        // Valid fields but an unknown topic: the whole update is undone.
        let mut p = get(&s.conn, id).unwrap();
        p.fields.name = "Changed".into();
        p.fields.topic_ids.insert(unknown());
        let err = update(&mut s.conn, &p).unwrap_err();
        assert!(matches!(err, Error::InvalidLink { .. }), "{err:?}");

        // Invalid field (empty name): rejected before touching the topics.
        let mut p = get(&s.conn, id).unwrap();
        p.fields.name = String::new();
        let err = update(&mut s.conn, &p).unwrap_err();
        assert!(matches!(err, Error::EmptyField { .. }), "{err:?}");

        let got = get(&s.conn, id).unwrap();
        assert_eq!(got.fields.name, "Original");
        assert_eq!(ids(&got.fields.topic_ids), [s.topic_a, s.topic_b]);
        assert!(s.conn.is_autocommit());
    }

    #[test]
    fn set_solved_touches_only_solved() {
        let mut s = setup();
        let id = s.create_with_topics("Toggle");

        set_solved(&s.conn, id, true).unwrap();
        let got = get(&s.conn, id).unwrap();
        assert!(got.fields.solved);
        assert_eq!(got.fields.name, "Toggle");
        assert_eq!(got.fields.topic_ids.len(), 2);

        set_solved(&s.conn, id, false).unwrap();
        assert!(!get(&s.conn, id).unwrap().fields.solved);

        assert!(matches!(
            set_solved(&s.conn, unknown(), true),
            Err(Error::NotFound {
                entity: Entity::Problem
            })
        ));
    }

    #[test]
    fn load_with_filters() {
        let mut s = setup();
        let conn = &s.conn;
        // Topics: t1, t1b in category c1; t2 in category c2.
        let t1: Id<Topic> = query_id(conn, "SELECT min(id) FROM topic");
        let c1: Id<Category> = query_id(
            conn,
            &format!("SELECT category_id FROM topic WHERE id = {}", t1.get()),
        );
        let t1b: Id<Topic> = query_id(
            conn,
            &format!(
                "SELECT min(id) FROM topic WHERE category_id = {} AND id <> {}",
                c1.get(),
                t1.get()
            ),
        );
        let t2: Id<Topic> = query_id(
            conn,
            &format!(
                "SELECT min(id) FROM topic WHERE category_id <> {}",
                c1.get()
            ),
        );
        let c2: Id<Category> = query_id(
            conn,
            &format!("SELECT category_id FROM topic WHERE id = {}", t2.get()),
        );
        assert!(
            t1b.get() > 0 && t2.get() > 0 && c1 != c2,
            "the seed has what we need"
        );

        // Inserted out of order on purpose: the result is sorted by name.
        for (name, solved, topics) in [
            ("E", false, vec![t2, t1]), // both categories; not in id order
            ("C", false, vec![t2]),
            ("A", false, vec![t1]),
            ("D", true, vec![]), // no topics
            ("B", true, vec![t1b]),
        ] {
            let mut p = s.problem(name);
            p.solved = solved;
            p.topic_ids = topics.into_iter().collect();
            create(&mut s.conn, &p).unwrap();
        }

        let names = |f: &Selection| -> String {
            let list = load(&s.conn, f).unwrap();
            list.iter()
                .map(|p| p.fields.name.as_str())
                .collect::<Vec<_>>()
                .join(",")
        };

        let topics = |f: &Selection| -> Vec<Vec<Id<Topic>>> {
            let list = load(&s.conn, f).unwrap();
            list.iter().map(|p| ids(&p.fields.topic_ids)).collect()
        };

        // Empty filter: everything, each problem with its own topics
        // in the order they were added.
        let mut f = Selection::default();
        assert_eq!(names(&f), "A,B,C,D,E");
        assert_eq!(
            topics(&f),
            [vec![t1], vec![t1b], vec![t2], vec![], vec![t2, t1]]
        );

        // Status only.
        f.status = FilterStatus::Solved;
        assert_eq!(names(&f), "B,D");
        f.status = FilterStatus::Unsolved;
        assert_eq!(names(&f), "A,C,E");
        f.status = FilterStatus::All;

        // One topic; two topics = any of them.
        f.topic_ids.insert(t1);
        assert_eq!(names(&f), "A,E");
        // All the topics of a match, not only the ticked one.
        assert_eq!(topics(&f), [vec![t1], vec![t2, t1]]);
        f.topic_ids.insert(t2);
        assert_eq!(names(&f), "A,C,E");
        f.topic_ids = IdSet::new();

        // A category = all its topics (t1 and t1b).
        f.category_ids.insert(c1);
        assert_eq!(names(&f), "A,B,E");
        // Category + topic of another category: union.
        f.topic_ids.insert(t2);
        assert_eq!(names(&f), "A,B,C,E");
        f.topic_ids = IdSet::new();
        // Both categories: E matches twice but appears once.
        f.category_ids.insert(c2);
        assert_eq!(names(&f), "A,B,C,E");

        // Selection + status.
        f.status = FilterStatus::Solved;
        assert_eq!(names(&f), "B");
        f.category_ids.remove(c1);
        assert_eq!(names(&f), ""); // c2 has no solved problem

        // Unknown ids simply match nothing.
        let unknown = Selection {
            topic_ids: [unknown()].into_iter().collect(),
            ..Selection::default()
        };
        assert_eq!(names(&unknown), "");
    }

    #[test]
    fn load_query_placeholders_match_values() {
        let f = Selection {
            status: FilterStatus::Unsolved,
            category_ids: [Id::new(7), Id::new(8)].into_iter().collect(),
            topic_ids: [Id::new(3)].into_iter().collect(),
        };
        let (sql, values) = load_query(&f);
        assert_eq!(sql.matches('?').count(), values.len());
        // Status first, then topics, then categories.
        assert_eq!(values, [0, 3, 7, 8]);
    }
}
