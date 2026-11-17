mod app;
mod db;
mod error;
#[allow(dead_code, unused_imports)] // nothing uses the model until steps 3 and 4
mod model;
mod paths;
mod ui;

use std::process::ExitCode;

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

/// Open the database, run the UI, close everything. Filled in step by step.
fn run() -> Result<()> {
    let db_path = paths::db_file()?;
    let _conn = db::open(&db_path)?; // used by the app layer in step 4
    Ok(())
}
