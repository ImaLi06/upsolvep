//! Application layer: global state plus the actions the UI can trigger.
//!
//! An action calls the repositories, reloads what changed and, on error,
//! turns it into a message for the user. Depends on `db` and `model`; never
//! on `ui`.
