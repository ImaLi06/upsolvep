//! The crate's error type, shared by every layer.

use std::fmt;
use std::path::PathBuf;

use rusqlite::ffi;

/// Anything that can go wrong below the UI.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// An SQLite error that is not one of the variants below.
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    /// A file system or terminal error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// The database file at `path` cannot be opened or set up: no access,
    /// not an SQLite file, locked by another program, ...
    #[error("cannot open the database {}: {source}", path.display())]
    Open {
        path: PathBuf,
        #[source]
        source: Box<Error>,
    },
    /// The terminal cannot be taken back after the user's editor, so the
    /// app exits; the note's text (edited or not) is kept in the file at
    /// `path`.
    #[error(
        "cannot take the terminal back after the editor ({source}); \
         the note text is kept in {}",
        path.display()
    )]
    EditKept {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// The user's data directory is unknown (e.g. `$HOME` is not set).
    #[error("cannot find the data directory (is $HOME set?)")]
    NoDataDir,
    /// No `entity` with the given id (it was deleted, or never existed).
    #[error("the {entity} no longer exists")]
    NotFound { entity: Entity },
    /// The default filter must always exist, so it cannot be deleted.
    #[error("the default filter cannot be deleted")]
    DefaultFilter,
    /// The default filter or its problems cannot be loaded, so it cannot
    /// replace the active filter (which is then not deleted).
    #[error("the default filter cannot be loaded: {source}")]
    LoadDefault {
        #[source]
        source: Box<Error>,
    },
    /// Another `entity` already uses this name (or name and year).
    #[error("a {entity} with that {} already exists", entity.unique_key())]
    Duplicate {
        entity: Entity,
        #[source]
        source: rusqlite::Error,
    },
    /// The name (or title) of `entity` is empty or missing.
    #[error("the {entity} {} is empty", entity.required_field())]
    EmptyField {
        entity: Entity,
        #[source]
        source: rusqlite::Error,
    },
    /// `entity` refers to something that does not exist (a deleted problem,
    /// an unknown topic, ...).
    #[error("the {entity} refers to something that no longer exists")]
    InvalidLink {
        entity: Entity,
        #[source]
        source: rusqlite::Error,
    },
    /// Another value of `entity` is out of range (e.g. a contest year <= 0).
    #[error("the {entity} has an invalid value")]
    Invalid {
        entity: Entity,
        #[source]
        source: rusqlite::Error,
    },
}

/// `Result` with this crate's `Error`, so signatures read `Result<T>`.
pub type Result<T> = std::result::Result<T, Error>;

/// The kind of item an error is about, so its message can say what went
/// wrong with what.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entity {
    Problem,
    Contest,
    Note,
    Filter,
}

impl Entity {
    /// The text field that cannot be empty.
    fn required_field(self) -> &'static str {
        match self {
            Entity::Note => "title",
            Entity::Problem | Entity::Contest | Entity::Filter => "name",
        }
    }

    /// What must be unique among entities of this kind.
    fn unique_key(self) -> &'static str {
        match self {
            Entity::Contest => "name and year",
            Entity::Problem | Entity::Note | Entity::Filter => self.required_field(),
        }
    }
}

impl fmt::Display for Entity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Entity::Problem => "problem",
            Entity::Contest => "contest",
            Entity::Note => "note",
            Entity::Filter => "filter",
        })
    }
}

impl Error {
    /// For `map_err` on a write of `entity`: a constraint failure becomes a
    /// typed variant about `entity`, any other error is unchanged.
    ///
    /// `.map_err(Error::on(Entity::Problem))?` works on both
    /// `rusqlite::Result` and this crate's `Result`.
    pub fn on<E: Into<Error>>(entity: Entity) -> impl Fn(E) -> Error {
        move |e| e.into().with_entity(entity)
    }

    /// The one place that reads SQLite constraint errors (by extended code).
    fn with_entity(self, entity: Entity) -> Error {
        let Error::Db(source) = self else {
            return self;
        };
        let rusqlite::Error::SqliteFailure(failure, message) = &source else {
            return Error::Db(source);
        };
        match failure.extended_code {
            // Not PRIMARYKEY: only junction tables have one that can clash,
            // and `IdSet` never holds an id twice. Were it to happen, "a
            // filter with that name already exists" would be wrong, so it
            // stays `Db`.
            ffi::SQLITE_CONSTRAINT_UNIQUE => Error::Duplicate { entity, source },
            ffi::SQLITE_CONSTRAINT_NOTNULL => Error::EmptyField { entity, source },
            ffi::SQLITE_CONSTRAINT_FOREIGNKEY => Error::InvalidLink { entity, source },
            ffi::SQLITE_CONSTRAINT_CHECK if is_empty_check(message.as_deref()) => {
                Error::EmptyField { entity, source }
            }
            ffi::SQLITE_CONSTRAINT_CHECK => Error::Invalid { entity, source },
            _ => Error::Db(source),
        }
    }
}

/// True for the schema's `CHECK (<column> <> '')`. SQLite names no column
/// for a CHECK, only its text ("CHECK constraint failed: name <> ''"), so
/// that text is the only way to tell an empty name from another bad value.
/// The tests below cover every CHECK the app can hit, in case it changes.
fn is_empty_check(message: Option<&str>) -> bool {
    message.is_some_and(|m| m.trim_end().ends_with("<> ''"))
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use rusqlite::{Connection, Params, params};

    use super::*;
    use crate::db;

    #[test]
    fn library_errors_keep_their_source() {
        let db = Error::from(rusqlite::Error::InvalidQuery);
        assert!(db.source().is_some());
        let io = Error::from(std::io::Error::other("disk full"));
        assert_eq!(io.source().unwrap().to_string(), "disk full");
        assert_eq!(io.to_string(), "I/O error: disk full");
    }

    #[test]
    fn own_errors_have_no_source() {
        let not_found = Error::NotFound {
            entity: Entity::Note,
        };
        for e in [Error::NoDataDir, not_found, Error::DefaultFilter] {
            assert!(e.source().is_none(), "{e}");
        }
    }

    #[test]
    fn edit_kept_names_the_file_and_keeps_its_source() {
        let err = Error::EditKept {
            path: PathBuf::from("/tmp/upsolvep-note-1-2-0.md"),
            source: std::io::Error::other("no tty"),
        };
        assert_eq!(
            err.to_string(),
            "cannot take the terminal back after the editor (no tty); \
             the note text is kept in /tmp/upsolvep-note-1-2-0.md"
        );
        assert_eq!(err.source().unwrap().to_string(), "no tty");
    }

    #[test]
    fn load_default_says_why_and_keeps_its_source() {
        let err = Error::LoadDefault {
            source: Box::new(Error::Io(std::io::Error::other("disk full"))),
        };
        assert_eq!(
            err.to_string(),
            "the default filter cannot be loaded: I/O error: disk full"
        );
        assert_eq!(err.source().unwrap().to_string(), "I/O error: disk full");
    }

    #[test]
    fn not_found_names_the_entity() {
        let err = Error::NotFound {
            entity: Entity::Problem,
        };
        assert_eq!(err.to_string(), "the problem no longer exists");
    }

    /// Run `sql` and map its error as a write of `entity` would.
    fn fail(conn: &Connection, sql: &str, values: impl Params, entity: Entity) -> Error {
        conn.execute(sql, values)
            .map_err(Error::on(entity))
            .expect_err(sql)
    }

    fn first_platform_id(conn: &Connection) -> i64 {
        conn.query_row("SELECT min(id) FROM platform", [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn unique_is_duplicate() {
        let conn = db::open_in_memory().unwrap();
        let sql = "INSERT INTO contest (name, year) VALUES ('ICPC', 2024)";
        conn.execute(sql, []).unwrap();
        let err = fail(&conn, sql, [], Entity::Contest);
        assert!(matches!(
            err,
            Error::Duplicate {
                entity: Entity::Contest,
                ..
            }
        ));
        assert_eq!(
            err.to_string(),
            "a contest with that name and year already exists"
        );
        assert!(err.source().is_some(), "the SQLite error is kept");

        let sql = "INSERT INTO saved_filter (name) VALUES ('Taken')";
        conn.execute(sql, []).unwrap();
        let err = fail(&conn, sql, [], Entity::Filter);
        assert_eq!(err.to_string(), "a filter with that name already exists");
    }

    #[test]
    fn duplicate_link_stays_db() {
        let conn = db::open_in_memory().unwrap();
        let sql = "INSERT INTO saved_filter_category (filter_id, category_id)
                   SELECT (SELECT min(id) FROM saved_filter), min(id) FROM category";
        conn.execute(sql, []).unwrap();
        let err = fail(&conn, sql, [], Entity::Filter);
        assert!(matches!(err, Error::Db(_)), "{err:?}");
    }

    #[test]
    fn empty_name_check_is_empty_field() {
        let conn = db::open_in_memory().unwrap();
        let cases = [
            (
                "INSERT INTO contest (name, year) VALUES ('', 2024)",
                Entity::Contest,
            ),
            (
                "INSERT INTO saved_filter (name) VALUES ('')",
                Entity::Filter,
            ),
            (
                "INSERT INTO note (title, created_at, updated_at) VALUES ('', 0, 0)",
                Entity::Note,
            ),
        ];
        for (sql, entity) in cases {
            let err = fail(&conn, sql, [], entity);
            assert!(
                matches!(err, Error::EmptyField { entity: e, .. } if e == entity),
                "{err:?}"
            );
        }
        let sql = "INSERT INTO problem (name, url, platform_id) VALUES ('', '', ?1)";
        let err = fail(
            &conn,
            sql,
            params![first_platform_id(&conn)],
            Entity::Problem,
        );
        assert!(matches!(err, Error::EmptyField { .. }), "{err:?}");
        assert_eq!(err.to_string(), "the problem name is empty");
    }

    #[test]
    fn note_names_its_title() {
        let conn = db::open_in_memory().unwrap();
        let sql = "INSERT INTO note (title, created_at, updated_at) VALUES ('', 0, 0)";
        assert_eq!(
            fail(&conn, sql, [], Entity::Note).to_string(),
            "the note title is empty"
        );
    }

    #[test]
    fn not_null_is_empty_field() {
        let conn = db::open_in_memory().unwrap();
        let sql = "INSERT INTO contest (name, year) VALUES (NULL, 2024)";
        let err = fail(&conn, sql, [], Entity::Contest);
        assert!(matches!(err, Error::EmptyField { .. }), "{err:?}");
    }

    #[test]
    fn other_check_is_invalid() {
        let conn = db::open_in_memory().unwrap();
        let sql = "INSERT INTO contest (name, year) VALUES ('ICPC', 0)";
        let err = fail(&conn, sql, [], Entity::Contest);
        assert!(matches!(err, Error::Invalid { .. }), "{err:?}");
        assert_eq!(err.to_string(), "the contest has an invalid value");
    }

    #[test]
    fn foreign_key_is_invalid_link() {
        let conn = db::open_in_memory().unwrap();
        let sql = "INSERT INTO problem (name, url, platform_id) VALUES ('A', '', 999999)";
        let err = fail(&conn, sql, [], Entity::Problem);
        assert!(matches!(err, Error::InvalidLink { .. }), "{err:?}");
        assert_eq!(
            err.to_string(),
            "the problem refers to something that no longer exists"
        );
    }

    #[test]
    fn other_errors_are_unchanged() {
        let conn = db::open_in_memory().unwrap();
        let err = fail(&conn, "SELECT * FROM no_such_table", [], Entity::Problem);
        assert!(matches!(err, Error::Db(_)), "{err:?}");
        let not_found = Error::NotFound {
            entity: Entity::Note,
        };
        let err = Error::on::<Error>(Entity::Problem)(not_found);
        assert!(
            matches!(
                err,
                Error::NotFound {
                    entity: Entity::Note
                }
            ),
            "{err:?}"
        );
    }

    #[test]
    fn without_entity_a_constraint_stays_db() {
        let conn = db::open_in_memory().unwrap();
        let err: Error = conn
            .execute("INSERT INTO contest (name, year) VALUES ('', 1)", [])
            .unwrap_err()
            .into();
        assert!(matches!(err, Error::Db(_)), "{err:?}");
    }
}
