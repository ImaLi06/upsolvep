// TEMPORARY (until step 5): the UI is what calls the app actions, so until
// it exists most of app/, db/ and model/ looks unused to the compiler.
#![allow(dead_code, unused_imports)]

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
            eprintln!("problems-tracker: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Open the database, load the state, run the UI. Everything is closed when
/// `app` goes out of scope.
fn run() -> Result<()> {
    let db_path = paths::db_file()?;
    let conn = db::open(&db_path)?;
    let _app = App::new(conn)?; // drawn by the UI in step 5
    Ok(())
}
