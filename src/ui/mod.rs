//! Terminal user interface: draws the `app` state and turns keys into calls
//! to app actions.
//!
//! Never talks to the database directly. Depends on `app` and `model`.
