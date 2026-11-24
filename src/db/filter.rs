//! Saved filters (see `Filter` and docs/architecture.md):
//!
//! - Exactly one default filter exists (created by the seed). It is the one
//!   active on startup and it cannot be deleted.
//! - Saved filters are named copies the user can activate later.
//! - Editing the active filter (default or saved) is stored with `update`.
//!
//! Invalid data (empty or repeated name, unknown category / topic) is
//! rejected by the schema with a constraint error.

use std::marker::PhantomData;

use rusqlite::types::{FromSql, FromSqlError, FromSqlResult, ToSql, ToSqlOutput, ValueRef};
use rusqlite::{Connection, OptionalExtension, Row, params};

use super::links::Links;
use crate::error::{Entity, Error, Result};
use crate::model::{Category, Filter, FilterStatus, Id, Topic};

const CATEGORIES: Links<Filter, Category> = Links {
    insert_sql: "INSERT INTO saved_filter_category (filter_id, category_id) VALUES (?1, ?2)",
    load_sql: "SELECT category_id FROM saved_filter_category WHERE filter_id = ?1 ORDER BY rowid",
    delete_sql: "DELETE FROM saved_filter_category WHERE filter_id = ?1",
    entities: PhantomData,
};

const TOPICS: Links<Filter, Topic> = Links {
    insert_sql: "INSERT INTO saved_filter_topic (filter_id, topic_id) VALUES (?1, ?2)",
    load_sql: "SELECT topic_id FROM saved_filter_topic WHERE filter_id = ?1 ORDER BY rowid",
    delete_sql: "DELETE FROM saved_filter_topic WHERE filter_id = ?1",
    entities: PhantomData,
};

/* FilterStatus <-> saved_filter.status. Implemented here, not in model/, so
 * the model does not depend on rusqlite. */

impl ToSql for FilterStatus {
    fn to_sql(&self) -> rusqlite::Result<ToSqlOutput<'_>> {
        Ok((*self as i64).into())
    }
}

impl FromSql for FilterStatus {
    fn column_result(value: ValueRef<'_>) -> FromSqlResult<Self> {
        let n = i64::column_result(value)?;
        FilterStatus::try_from(n).map_err(FromSqlError::OutOfRange)
    }
}

/// Columns read by `read_row`, in this order.
const COLUMNS: &str = "id, name, is_default, status";

/// A filter from a row of `SELECT COLUMNS`, without its selections yet.
fn read_row(row: &Row) -> rusqlite::Result<Filter> {
    Ok(Filter {
        id: row.get(0)?,
        name: Some(row.get(1)?),
        is_default: row.get(2)?,
        status: row.get(3)?, // through FromSql above
        ..Filter::default()
    })
}

/// Fill in the selections of a filter read with `read_row`.
fn load_selections(conn: &Connection, f: &mut Filter) -> Result<()> {
    f.category_ids = CATEGORIES.load(conn, f.id)?;
    f.topic_ids = TOPICS.load(conn, f.id)?;
    Ok(())
}

/// Filter `id` with its selections (in the order they were added).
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
    load_selections(conn, &mut f)?;
    Ok(f)
}

/// The default filter, with its selections.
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
pub fn load_saved(conn: &Connection) -> Result<Vec<Filter>> {
    let mut st = conn.prepare(&format!(
        "SELECT {COLUMNS} FROM saved_filter
         WHERE is_default = 0 ORDER BY name COLLATE NOCASE"
    ))?;
    let mut filters = st
        .query_map([], read_row)?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    for f in &mut filters {
        load_selections(conn, f)?;
    }
    Ok(filters)
}

/// Store the status and selections of filter `f.id` (its old selections are
/// replaced), all or nothing. The name and is_default are not changed.
pub fn update(conn: &mut Connection, f: &Filter) -> Result<()> {
    let tx = conn.transaction()?;
    let changed = tx
        .execute(
            "UPDATE saved_filter SET status = ?1 WHERE id = ?2",
            params![f.status, f.id],
        )
        .map_err(Error::on(Entity::Filter))?;
    if changed == 0 {
        return Err(Error::NotFound {
            entity: Entity::Filter,
        });
    }
    CATEGORIES
        .replace(&tx, f.id, &f.category_ids)
        .map_err(Error::on(Entity::Filter))?;
    TOPICS
        .replace(&tx, f.id, &f.topic_ids)
        .map_err(Error::on(Entity::Filter))?;
    tx.commit()?;
    Ok(())
}

/// Create a new saved filter called `name` with the status and selections
/// of `f` (`f` itself is not changed), all or nothing. Returns its id.
pub fn save_as(conn: &mut Connection, f: &Filter, name: &str) -> Result<Id<Filter>> {
    let tx = conn.transaction()?;
    tx.execute(
        "INSERT INTO saved_filter (name, is_default, status) VALUES (?1, 0, ?2)",
        params![name, f.status],
    )
    .map_err(Error::on(Entity::Filter))?;
    let id = Id::new(tx.last_insert_rowid());
    CATEGORIES
        .insert(&tx, id, &f.category_ids)
        .map_err(Error::on(Entity::Filter))?;
    TOPICS
        .insert(&tx, id, &f.topic_ids)
        .map_err(Error::on(Entity::Filter))?;
    tx.commit()?;
    Ok(id)
}

/// Delete saved filter `id`; its selections go with it (ON DELETE CASCADE).
/// The default filter is never deleted.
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
        let bad = conn.query_row("SELECT 7", [], |r| r.get::<_, FilterStatus>(0));
        assert!(bad.is_err());
    }

    #[test]
    fn default_filter() {
        let s = setup();
        let f = get_default(&s.conn).unwrap();
        assert!(f.id.get() > 0 && f.is_default);
        assert_eq!(f.name.as_deref(), Some("Default"));
        assert_eq!(f.status, FilterStatus::All);
        assert!(!f.has_selection());
    }

    #[test]
    fn update_replaces_status_and_selections() {
        let mut s = setup();
        let mut f = get_default(&s.conn).unwrap();
        f.status = FilterStatus::Solved;
        f.category_ids.insert(s.cat_b);
        f.topic_ids = [s.topic_b, s.topic_a].into_iter().collect(); // order kept
        update(&mut s.conn, &f).unwrap();

        let mut got = get_default(&s.conn).unwrap();
        assert_eq!(got.status, FilterStatus::Solved);
        assert_eq!(ids(&got.category_ids), [s.cat_b]);
        assert_eq!(ids(&got.topic_ids), [s.topic_b, s.topic_a]);
        assert_eq!(got.name.as_deref(), Some("Default")); // untouched
        assert!(got.is_default);

        // Selections are replaced, not merged.
        got.category_ids = IdSet::new();
        got.topic_ids.remove(s.topic_b);
        got.status = FilterStatus::All;
        update(&mut s.conn, &got).unwrap();

        let got = get_default(&s.conn).unwrap();
        assert_eq!(got.status, FilterStatus::All);
        assert!(got.category_ids.is_empty());
        assert_eq!(ids(&got.topic_ids), [s.topic_a]);
    }

    #[test]
    fn update_missing() {
        let mut s = setup();
        let f = Filter {
            id: unknown(),
            topic_ids: [s.topic_a].into_iter().collect(),
            ..Filter::default()
        };
        assert!(matches!(
            update(&mut s.conn, &f),
            Err(Error::NotFound {
                entity: Entity::Filter
            })
        ));
        assert_eq!(s.count_links(), 0, "no orphan links");
    }

    #[test]
    fn update_is_atomic() {
        let mut s = setup();
        let before = get_default(&s.conn).unwrap();

        let mut f = before.clone();
        f.status = FilterStatus::Unsolved;
        f.category_ids.insert(s.cat_a);
        f.topic_ids.insert(unknown());
        let err = update(&mut s.conn, &f).unwrap_err();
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
    fn save_as_makes_an_independent_copy() {
        let mut s = setup();
        let mut def = get_default(&s.conn).unwrap();
        def.status = FilterStatus::Unsolved;
        def.category_ids.insert(s.cat_a);

        let id = save_as(&mut s.conn, &def, "Graphs to do").unwrap();
        assert_ne!(id, def.id);

        let mut saved = get(&s.conn, id).unwrap();
        assert_eq!(saved.name.as_deref(), Some("Graphs to do"));
        assert!(!saved.is_default);
        assert!(saved.same_selection(&def));

        // Editing the saved filter leaves the default as it was.
        saved.status = FilterStatus::Solved;
        update(&mut s.conn, &saved).unwrap();
        assert_eq!(get_default(&s.conn).unwrap().status, FilterStatus::All);
    }

    #[test]
    fn save_as_rejects_invalid() {
        let mut s = setup();
        save_as(&mut s.conn, &Filter::default(), "Taken").unwrap();
        let filters = query_int(&s.conn, "SELECT count(*) FROM saved_filter");
        let links = s.count_links();

        let empty = Filter::default();
        let err = save_as(&mut s.conn, &empty, "").unwrap_err();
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
            let err = save_as(&mut s.conn, &empty, name).unwrap_err();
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
        let half_valid = Filter {
            category_ids: [unknown()].into_iter().collect(),
            ..Filter::default()
        };
        let err = save_as(&mut s.conn, &half_valid, "Half valid").unwrap_err();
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
        let with_category = Filter {
            category_ids: [s.cat_a].into_iter().collect(),
            ..Filter::default()
        };
        save_as(&mut s.conn, &Filter::default(), "zeta").unwrap();
        save_as(&mut s.conn, &with_category, "Graphs").unwrap();
        save_as(&mut s.conn, &Filter::default(), "Alpha").unwrap();

        let list = load_saved(&s.conn).unwrap();
        let names: Vec<_> = list.iter().map(|f| f.name.as_deref().unwrap()).collect();
        assert_eq!(names, ["Alpha", "Graphs", "zeta"]); // case-insensitive
        assert!(list.iter().all(|f| !f.is_default));
        assert_eq!(ids(&list[1].category_ids), [s.cat_a]); // selections loaded
    }

    #[test]
    fn delete_saved_and_never_the_default() {
        let mut s = setup();
        let f = Filter {
            category_ids: [s.cat_a].into_iter().collect(),
            topic_ids: [s.topic_a].into_iter().collect(),
            ..Filter::default()
        };
        let id = save_as(&mut s.conn, &f, "To delete").unwrap();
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
