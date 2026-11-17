// The compiler rejects any `unsafe` in this crate (dependencies are not
// affected). `forbid`, unlike `deny`, cannot be undone by an `allow`.
#![forbid(unsafe_code)]

mod app;
mod db;
mod error;
mod model;
mod paths;
mod ui;

use std::process::ExitCode;

use app::App;
use error::Result;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("upsolvep: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Open the database, load the state, run the UI. Everything is closed when
/// `app` goes out of scope.
fn run() -> Result<()> {
    let db_path = paths::db_file()?;
    let conn = db::open(&db_path)?;
    let mut app = App::new(conn)?;
    ui::run(&mut app)
}
