//! Saved filters (see `Filter` and docs/architecture.md):
//!
//! - Exactly one default filter exists (created by the seed). It is the one
//!   active on startup and it cannot be deleted.
//! - Saved filters are named copies the user can activate later.
//! - Editing the active filter (default or saved) is stored with `set_selection`.
//!
//! Invalid data (empty or repeated name, unknown category / topic) is
//! rejected by the schema with a constraint error.

use std::marker::PhantomData;

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use rusqlite::{Connection, OptionalExtension, Row, params};

use super::expect_changed;
use super::links::Links;
use crate::error::{Entity, Error, Result};
use crate::model::{Category, Filter, FilterStatus, Id, IdSet, Selection, Topic};

const CATEGORIES: Links<Filter, Category> = Links {
    insert_sql: "INSERT INTO saved_filter_category (filter_id, category_id) VALUES (?1, ?2)",
    load_sql: "SELECT category_id FROM saved_filter_category WHERE filter_id = ?1 ORDER BY rowid",
    load_all_sql: "SELECT filter_id, category_id FROM saved_filter_category ORDER BY rowid",
    delete_sql: "DELETE FROM saved_filter_category WHERE filter_id = ?1",
    entities: PhantomData,
};

const TOPICS: Links<Filter, Topic> = Links {
    insert_sql: "INSERT INTO saved_filter_topic (filter_id, topic_id) VALUES (?1, ?2)",
    load_sql: "SELECT topic_id FROM saved_filter_topic WHERE filter_id = ?1 ORDER BY rowid",
    load_all_sql: "SELECT filter_id, topic_id FROM saved_filter_topic ORDER BY rowid",
    delete_sql: "DELETE FROM saved_filter_topic WHERE filter_id = ?1",
    entities: PhantomData,
};

/* FilterStatus <-> saved_filter.status (0, 1, 2; the schema's CHECK).
 * Implemented here, not in model/, so the model knows nothing of storage. */

impl ToSql for FilterStatus {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        let n: i64 = match self {
            FilterStatus::All => 0,
            FilterStatus::Unsolved => 1,
            FilterStatus::Solved => 2,
        };
        Ok(n.into())
    }
}

impl FromSql for FilterStatus {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        match i64::column_result(value)? {
            0 => Ok(FilterStatus::All),
            1 => Ok(FilterStatus::Unsolved),
            2 => Ok(FilterStatus::Solved),
            other => Err(FromSqlError::OutOfRange(other)),
        }
    }
}

/// Columns read by `read_row`, in this order.
const COLUMNS: &str = "id, name, is_default, status";

/// A filter from a row of `SELECT COLUMNS`, without its selections yet.
fn read_row(row: &Row) -> rusqlite::Result<Filter> {
    Ok(Filter {
        id: row.get(0)?,
        name: row.get(1)?,
        is_default: row.get(2)?,
        selection: Selection {
            status: row.get(3)?, // through FromSql above
            category_ids: IdSet::new(),
            topic_ids: IdSet::new(),
        },
    })
}

/// Filter `id` with its selections (in the order they were added).
///
/// # Errors
///
/// - `Error::NotFound` if no filter has id `id`.
/// - `Error::Db` for any other database failure, e.g. a stored status out
///   of range.
pub fn get(conn: &Connection, id: Id<Filter>) -> Result<Filter> {
    let mut f = conn
        .query_row(
            &format!("SELECT {COLUMNS} FROM saved_filter WHERE id = ?1"),
            [id],
            read_row,
        )
        .optional()?
        .ok_or(Error::NotFound {
            entity: Entity::Filter,
        })?;
    f.selection.category_ids = CATEGORIES.load(conn, f.id)?;
    f.selection.topic_ids = TOPICS.load(conn, f.id)?;
    Ok(f)
}

/// The default filter, with its selections.
///
/// # Errors
///
/// - `Error::NotFound` if there is no default filter (the seed was not
///   applied).
/// - `Error::Db` for any other database failure.
pub fn get_default(conn: &Connection) -> Result<Filter> {
    let id: Id<Filter> = conn
        .query_row(
            "SELECT id FROM saved_filter WHERE is_default = 1",
            [],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(Error::NotFound {
            entity: Entity::Filter,
        })?; // only if the seed was not applied; the generic message is fine
    get(conn, id)
}

/// Every saved (non-default) filter with its selections, ordered by name.
///
/// # Errors
///
/// `Error::Db` if a query fails or a stored status is out of range.
pub fn load_saved(conn: &Connection) -> Result<Vec<Filter>> {
    let mut st = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM saved_filter
         WHERE is_default = 0 ORDER BY name COLLATE NOCASE"
    ))?;
    let mut filters = st
        .query_map([], read_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    let mut categories = CATEGORIES.load_all(conn)?;
    let mut topics = TOPICS.load_all(conn)?;
    for f in &mut filters {
        // No entry: nothing of that kind is ticked.
        f.selection.category_ids = categories.remove(&f.id).unwrap_or_default();
        f.selection.topic_ids = topics.remove(&f.id).unwrap_or_default();
    }
    Ok(filters)
}

/// Store `s` as the selection of filter `id` (its old one is replaced), all
/// or nothing. The name and is_default are not changed.
///
/// # Errors
///
/// - `Error::NotFound` if no filter has id `id`.
/// - `Error::InvalidLink` if a category or topic does not exist.
/// - `Error::Db` for any other database failure.
pub fn set_selection(conn: &mut Connection, id: Id<Filter>, s: &Selection) -> Result<()> {
    let tx = conn.transaction()?;
    let changed = tx
        .execute(
            "UPDATE saved_filter SET status = ?1 WHERE id = ?2",
            params![s.status, id],
        )
        .map_err(Error::on(Entity::Filter))?;
    expect_changed(changed, Entity::Filter)?;
    CATEGORIES
        .replace(&tx, id, &s.category_ids)
        .map_err(Error::on(Entity::Filter))?;
    TOPICS
        .replace(&tx, id, &s.topic_ids)
        .map_err(Error::on(Entity::Filter))?;
    tx.commit()?;
    Ok(())
}

/// Create a new saved filter called `name` with selection `s`, all or
/// nothing. Returns its id.
///
/// # Errors
///
/// - `Error::Duplicate` if a filter called `name` exists.
/// - `Error::EmptyField` if `name` is empty.
/// - `Error::InvalidLink` if a category or topic does not exist.
/// - `Error::Db` for any other database failure.
pub fn create(conn: &mut Connection, name: &str, s: &Selection) -> Result<Id<Filter>> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO saved_filter (name, is_default, status) VALUES (?1, 0, ?2)",
        params![name, s.status],
    )
    .map_err(Error::on(Entity::Filter))?;
    let id = Id::new(tx.last_insert_rowid());
    CATEGORIES
        .insert(&tx, id, &s.category_ids)
        .map_err(Error::on(Entity::Filter))?;
    TOPICS
        .insert(&tx, id, &s.topic_ids)
        .map_err(Error::on(Entity::Filter))?;
    tx.commit()?;
    Ok(id)
}

/// Delete saved filter `id`; its selections go with it (ON DELETE CASCADE).
/// The default filter is never deleted.
///
/// # Errors
///
/// - `Error::DefaultFilter` if `id` is the default filter.
/// - `Error::NotFound` if no filter has id `id`.
/// - `Error::Db` for any other database failure.
pub fn delete(conn: &Connection, id: Id<Filter>) -> Result<()> {
    let changed = conn.execute(
        "DELETE FROM saved_filter WHERE id = ?1 AND is_default = 0",
        [id],
    )?;
    if changed > 0 {
        return Ok(());
    }
    // Nothing deleted: either it is the default, or it does not exist.
    let exists = conn
        .query_row("SELECT 1 FROM saved_filter WHERE id = ?1", [id], |_| Ok(()))
        .optional()?
        .is_some();
    Err(if exists {
        Error::DefaultFilter
    } else {
        Error::NotFound {
            entity: Entity::Filter,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::open_in_memory;
    use crate::db::testing::{query_id, query_int, unknown};
    use crate::model::IdSet;

    /// A database plus seeded ids to build selections with.
    struct Setup {
        conn: Connection,
        cat_a: Id<Category>,
        cat_b: Id<Category>,
        topic_a: Id<Topic>,
        topic_b: Id<Topic>,
    }

    fn setup() -> Setup {
        let conn = open_in_memory().unwrap();
        let cat_a = query_id(&conn, "SELECT min(id) FROM category");
        let cat_b = query_id(&conn, "SELECT max(id) FROM category");
        let topic_a = query_id(&conn, "SELECT min(id) FROM topic");
        let topic_b = query_id(&conn, "SELECT max(id) FROM topic");
        assert!(
            cat_b > cat_a && topic_b > topic_a,
            "the seed has two of each"
        );
        Setup {
            conn,
            cat_a,
            cat_b,
            topic_a,
            topic_b,
        }
    }

    impl Setup {
        fn count_links(&self) -> i64 {
            query_int(
                &self.conn,
                "SELECT (SELECT count(*) FROM saved_filter_category)
                      + (SELECT count(*) FROM saved_filter_topic)",
            )
        }
    }

    fn ids<T>(s: &IdSet<T>) -> Vec<Id<T>> {
        s.iter().collect()
    }

    #[test]
    fn status_round_trips_through_sql() {
        let conn = Connection::open_in_memory().unwrap();
        for s in [
            FilterStatus::All,
            FilterStatus::Unsolved,
            FilterStatus::Solved,
        ] {
            let back: FilterStatus = conn.query_row("SELECT ?1", [s], |r| r.get(0)).unwrap();
            assert_eq!(back, s);
        }
        // The stored values are the schema's: 0 all, 1 unsolved, 2 solved.
        let stored =
            |s: FilterStatus| -> i64 { conn.query_row("SELECT ?1", [s], |r| r.get(0)).unwrap() };
        assert_eq!(
            [
                stored(FilterStatus::All),
                stored(FilterStatus::Unsolved),
                stored(FilterStatus::Solved)
            ],
            [0, 1, 2]
        );
        let bad = conn.query_row("SELECT 7", [], |r| r.get::<_, FilterStatus>(0));
        assert!(bad.is_err());
    }

    #[test]
    fn default_filter() {
        let s = setup();
        let f = get_default(&s.conn).unwrap();
        assert!(f.id.get() > 0 && f.is_default);
        assert_eq!(f.name, "Default");
        assert_eq!(f.selection.status, FilterStatus::All);
        assert!(!f.selection.has_ticks());
    }

    #[test]
    fn set_selection_replaces_status_and_selections() {
        let mut s = setup();
        let mut f = get_default(&s.conn).unwrap();
        f.selection.status = FilterStatus::Solved;
        f.selection.category_ids.insert(s.cat_b);
        f.selection.topic_ids = [s.topic_b, s.topic_a].into_iter().collect(); // order kept
        set_selection(&mut s.conn, f.id, &f.selection).unwrap();

        let mut got = get_default(&s.conn).unwrap();
        assert_eq!(got.selection.status, FilterStatus::Solved);
        assert_eq!(ids(&got.selection.category_ids), [s.cat_b]);
        assert_eq!(ids(&got.selection.topic_ids), [s.topic_b, s.topic_a]);
        assert_eq!(got.name, "Default"); // untouched
        assert!(got.is_default);

        // Selections are replaced, not merged.
        got.selection.category_ids = IdSet::new();
        got.selection.topic_ids.remove(s.topic_b);
        got.selection.status = FilterStatus::All;
        set_selection(&mut s.conn, got.id, &got.selection).unwrap();

        let got = get_default(&s.conn).unwrap();
        assert_eq!(got.selection.status, FilterStatus::All);
        assert!(got.selection.category_ids.is_empty());
        assert_eq!(ids(&got.selection.topic_ids), [s.topic_a]);
    }

    #[test]
    fn set_selection_missing() {
        let mut s = setup();
        let selection = Selection {
            topic_ids: [s.topic_a].into_iter().collect(),
            ..Selection::default()
        };
        assert!(matches!(
            set_selection(&mut s.conn, unknown(), &selection),
            Err(Error::NotFound {
                entity: Entity::Filter
            })
        ));
        assert_eq!(s.count_links(), 0, "no orphan links");
    }

    #[test]
    fn set_selection_is_atomic() {
        let mut s = setup();
        let before = get_default(&s.conn).unwrap();

        let mut f = before.clone();
        f.selection.status = FilterStatus::Unsolved;
        f.selection.category_ids.insert(s.cat_a);
        f.selection.topic_ids.insert(unknown());
        let err = set_selection(&mut s.conn, f.id, &f.selection).unwrap_err();
        assert!(
            matches!(
                err,
                Error::InvalidLink {
                    entity: Entity::Filter,
                    ..
                }
            ),
            "{err:?}"
        );

        assert_eq!(get_default(&s.conn).unwrap(), before);
        assert!(s.conn.is_autocommit(), "no transaction left open");
    }

    #[test]
    fn create_makes_an_independent_copy() {
        let mut s = setup();
        let mut def = get_default(&s.conn).unwrap();
        def.selection.status = FilterStatus::Unsolved;
        def.selection.category_ids.insert(s.cat_a);

        let id = create(&mut s.conn, "Graphs to do", &def.selection).unwrap();
        assert_ne!(id, def.id);

        let mut saved = get(&s.conn, id).unwrap();
        assert_eq!(saved.name, "Graphs to do");
        assert!(!saved.is_default);
        assert_eq!(saved.selection, def.selection);

        // Editing the saved filter leaves the default as it was.
        saved.selection.status = FilterStatus::Solved;
        set_selection(&mut s.conn, saved.id, &saved.selection).unwrap();
        assert_eq!(
            get_default(&s.conn).unwrap().selection.status,
            FilterStatus::All
        );
    }

    #[test]
    fn create_rejects_invalid() {
        let mut s = setup();
        create(&mut s.conn, "Taken", &Selection::default()).unwrap();
        let filters = query_int(&s.conn, "SELECT count(*) FROM saved_filter");
        let links = s.count_links();

        let empty = Selection::default();
        let err = create(&mut s.conn, "", &empty).unwrap_err();
        assert!(
            matches!(
                err,
                Error::EmptyField {
                    entity: Entity::Filter,
                    ..
                }
            ),
            "{err:?}"
        );
        for name in ["Default", "Taken"] {
            let err = create(&mut s.conn, name, &empty).unwrap_err();
            assert!(
                matches!(
                    err,
                    Error::Duplicate {
                        entity: Entity::Filter,
                        ..
                    }
                ),
                "{name:?}: {err:?}"
            );
        }
        // Valid name, unknown category: the new filter row is undone too.
        let half_valid = Selection {
            category_ids: [unknown()].into_iter().collect(),
            ..Selection::default()
        };
        let err = create(&mut s.conn, "Half valid", &half_valid).unwrap_err();
        assert!(matches!(err, Error::InvalidLink { .. }), "{err:?}");

        assert_eq!(
            query_int(&s.conn, "SELECT count(*) FROM saved_filter"),
            filters
        );
        assert_eq!(s.count_links(), links);
    }

    #[test]
    fn load_saved_sorted_without_default() {
        let mut s = setup();
        let with_category = Selection {
            category_ids: [s.cat_a].into_iter().collect(),
            ..Selection::default()
        };
        create(&mut s.conn, "zeta", &Selection::default()).unwrap();
        create(&mut s.conn, "Graphs", &with_category).unwrap();
        create(&mut s.conn, "Alpha", &Selection::default()).unwrap();

        let list = load_saved(&s.conn).unwrap();
        let names: Vec<_> = list.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Graphs", "zeta"]); // case-insensitive
        assert!(list.iter().all(|f| !f.is_default));
        assert_eq!(ids(&list[1].selection.category_ids), [s.cat_a]); // selections loaded
    }

    #[test]
    fn load_saved_gives_each_filter_its_own_selection_in_order() {
        let mut s = setup();
        // Not in id order.
        let categories: IdSet<Category> = [s.cat_b, s.cat_a].into_iter().collect();
        let topics: IdSet<Topic> = [s.topic_b, s.topic_a].into_iter().collect();
        let both = Selection {
            category_ids: categories.clone(),
            topic_ids: topics.clone(),
            ..Selection::default()
        };
        let only_categories = Selection {
            category_ids: categories,
            ..Selection::default()
        };
        let only_topics = Selection {
            topic_ids: topics,
            ..Selection::default()
        };
        // The default filter has ticks too: they must not reach the others.
        let default_id = get_default(&s.conn).unwrap().id;
        set_selection(&mut s.conn, default_id, &both).unwrap();
        // Named so that the list comes back in this order.
        let saved = [
            ("a", both),
            ("b", only_categories),
            ("c", only_topics),
            ("d", Selection::default()),
        ];
        for (name, selection) in &saved {
            create(&mut s.conn, name, selection).unwrap();
        }

        let list = load_saved(&s.conn).unwrap();
        assert_eq!(list.len(), saved.len());
        for (got, (name, expected)) in list.iter().zip(&saved) {
            assert_eq!(got.name, *name);
            let got = &got.selection;
            assert_eq!(
                ids(&got.category_ids),
                ids(&expected.category_ids),
                "{name}"
            );
            assert_eq!(ids(&got.topic_ids), ids(&expected.topic_ids), "{name}");
        }
    }

    #[test]
    fn delete_saved_and_never_the_default() {
        let mut s = setup();
        let f = Selection {
            category_ids: [s.cat_a].into_iter().collect(),
            topic_ids: [s.topic_a].into_iter().collect(),
            ..Selection::default()
        };
        let id = create(&mut s.conn, "To delete", &f).unwrap();
        assert_eq!(s.count_links(), 2);

        delete(&s.conn, id).unwrap();
        assert!(matches!(
            get(&s.conn, id),
            Err(Error::NotFound {
                entity: Entity::Filter
            })
        ));
        assert_eq!(s.count_links(), 0); // ON DELETE CASCADE
        assert!(matches!(
            delete(&s.conn, id),
            Err(Error::NotFound {
                entity: Entity::Filter
            })
        ));

        let def = get_default(&s.conn).unwrap();
        assert!(matches!(delete(&s.conn, def.id), Err(Error::DefaultFilter)));
        assert_eq!(get_default(&s.conn).unwrap().id, def.id);
    }

    #[test]
    fn get_missing() {
        let s = setup();
        assert!(matches!(
            get(&s.conn, unknown()),
            Err(Error::NotFound {
                entity: Entity::Filter
            })
        ));
    }
}
