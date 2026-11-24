//! Where the database file lives.

use std::fs;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// Directory inside the user's data directory. Debug builds (`cargo run`)
/// use their own, so development never touches the real database.
const APP_DIR: &str = if cfg!(debug_assertions) {
    "upsolvep-dev"
} else {
    "upsolvep"
};

const DB_NAME: &str = "problems.db";

/// Path of the database file, creating its directory if missing.
///
/// On Linux: `$XDG_DATA_HOME/upsolvep/problems.db`, by default
/// `~/.local/share/upsolvep/problems.db`.
pub fn db_file() -> Result<PathBuf> {
    let data_dir = dirs::data_dir().ok_or(Error::NoDataDir)?;
    db_file_in(&data_dir)
}

/// Same as `db_file`, inside a given data directory (lets tests use a
/// temporary one).
fn db_file_in(data_dir: &Path) -> Result<PathBuf> {
    let dir = data_dir.join(APP_DIR);
    create_private_dir(&dir)?;
    Ok(dir.join(DB_NAME))
}

/// Create `dir` and any missing parents, like `mkdir -p`. On Unix the
/// directories are private to the user (0700).
fn create_private_dir(dir: &Path) -> Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir)?;
    Ok(())
}

/// Also used by other modules' tests (`TempDir`).
#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A fresh, empty directory under the system temp dir; removed on drop.
    pub(crate) struct TempDir(pub(crate) PathBuf);

    impl TempDir {
        /// `name` must be unique among tests: they run in parallel.
        pub(crate) fn new(name: &str) -> TempDir {
            let path =
                std::env::temp_dir().join(format!("upsolvep-test-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            TempDir(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn creates_missing_directories() {
        let tmp = TempDir::new("missing");
        let data_dir = tmp.0.join("a/b"); // neither exists yet

        let file = db_file_in(&data_dir).unwrap();

        assert_eq!(file, data_dir.join(APP_DIR).join(DB_NAME));
        assert!(data_dir.join(APP_DIR).is_dir());
        assert!(
            !file.exists(),
            "only the directory is created, not the file"
        );
    }

    #[test]
    fn existing_directory_is_fine() {
        let tmp = TempDir::new("existing");
        db_file_in(&tmp.0).unwrap();
        db_file_in(&tmp.0).unwrap(); // second call must not fail
    }

    #[cfg(unix)]
    #[test]
    fn directory_is_private() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = TempDir::new("private");
        db_file_in(&tmp.0).unwrap();

        let mode = fs::metadata(tmp.0.join(APP_DIR))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn debug_builds_use_the_dev_directory() {
        // `cargo test` builds with debug assertions on.
        assert_eq!(APP_DIR, "upsolvep-dev");
    }
}
