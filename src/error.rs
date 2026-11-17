//! The crate's error type, shared by every layer.

use std::fmt;

/// Anything that can go wrong below the UI.
#[derive(Debug)]
pub enum Error {
    /// An SQLite error: failed query, constraint violation, ...
    Db(rusqlite::Error),
    /// A file system or terminal error.
    Io(std::io::Error),
    /// The user's data directory is unknown (e.g. `$HOME` is not set).
    NoDataDir,
    /// No row with the given id (it was deleted, or never existed).
    NotFound,
    /// The default filter must always exist, so it cannot be deleted.
    DefaultFilter,
}

/// `Result` with this crate's `Error`, so signatures read `Result<T>`.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// True if the schema rejected the data (CHECK, NOT NULL, UNIQUE or a
    /// foreign key): what C returned as SQLITE_CONSTRAINT.
    pub fn is_constraint(&self) -> bool {
        matches!(
            self,
            Error::Db(rusqlite::Error::SqliteFailure(f, _))
                if f.code == rusqlite::ErrorCode::ConstraintViolation
        )
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Db(e) => write!(f, "database error: {e}"),
            Error::Io(e) => write!(f, "I/O error: {e}"),
            Error::NoDataDir => write!(f, "cannot find the data directory (is $HOME set?)"),
            Error::NotFound => write!(f, "not found"),
            Error::DefaultFilter => write!(f, "the default filter cannot be deleted"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Error::Db(e) => Some(e),
            Error::Io(e) => Some(e),
            Error::NoDataDir | Error::NotFound | Error::DefaultFilter => None,
        }
    }
}

/* These let `?` convert library errors into ours automatically. */

impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        Error::Db(e)
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}
