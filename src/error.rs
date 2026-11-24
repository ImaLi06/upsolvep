//! The crate's error type, shared by every layer.

/// Anything that can go wrong below the UI.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// An SQLite error: failed query, constraint violation, ...
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    /// A file system or terminal error.
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    /// The user's data directory is unknown (e.g. `$HOME` is not set).
    #[error("cannot find the data directory (is $HOME set?)")]
    NoDataDir,
    /// No row with the given id (it was deleted, or never existed).
    #[error("not found")]
    NotFound,
    /// The default filter must always exist, so it cannot be deleted.
    #[error("the default filter cannot be deleted")]
    DefaultFilter,
}

/// `Result` with this crate's `Error`, so signatures read `Result<T>`.
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    /// True if the schema rejected the data (CHECK, NOT NULL, UNIQUE or a
    /// foreign key).
    pub fn is_constraint(&self) -> bool {
        matches!(
            self,
            Error::Db(rusqlite::Error::SqliteFailure(f, _))
                if f.code == rusqlite::ErrorCode::ConstraintViolation
        )
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as _;

    use super::*;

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
        for e in [Error::NoDataDir, Error::NotFound, Error::DefaultFilter] {
            assert!(e.source().is_none(), "{e}");
        }
    }
}
