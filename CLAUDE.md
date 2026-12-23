# upsolvep

## Overview

A terminal app (TUI) to keep a personal log of competitive programming problems
(Codeforces, AtCoder, CSES, ...): save them, tag them by topic, mark them solved,
filter the list to choose what to practice next, and write Markdown notes linked
to topics and problems. Single user, local only: no account, no server, no network.

- **Stack**: Rust (edition 2024), ratatui + crossterm, SQLite via rusqlite
  (`bundled`, compiled into the binary).
- **Data**: one SQLite file in the user's data directory
  (`~/.local/share/upsolvep/problems.db` on Linux). Debug builds use
  `upsolvep-dev/` instead and never touch the real data.
- **Catalog vs user data**: platforms, categories and topics are seeded and not
  editable from the app; problems, contests, notes and saved filters belong to the
  user.
- **Layers**: `ui` (ratatui views) → `app` (state and actions) → `db` (SQLite),
  all using `model` (plain types, no I/O); see Architecture.
- **Docs**: `README.md` (user guide), `docs/architecture.md`, `docs/testing.md`,
  `docs/scope.md` (done and next), `docs/schema.puml` (schema).

## Workflow

1. **Size**: small changes (one file, obvious fix) go straight to code. Anything
   bigger (feature, schema change, several layers, unclear approach) needs a plan.
2. **Plan**: numbered steps (`N1`, `N2`, ...). Each step builds and passes tests,
   and lists the files and layers it touches. Put open questions at the end.
   Wait for approval before coding.
3. **Code**: one step at a time, only what the step says. Note other ideas as
   follow-ups. If the plan is wrong, stop and say so.
4. **Review**: run the checks in After Each Step, including the `reviewer` agent.
5. **Hand-off**: commit only when asked, one commit per step (`<area>: <change>`).
   If work stops partway, update `PENDING.md`.

## Commands

```sh
cargo run                                  # debug build, uses upsolvep-dev/ data
cargo test
cargo clippy --all-targets -- -D warnings  # warnings fail
cargo fmt
cargo install --path .                     # release build to ~/.cargo/bin
```

- Debug builds never touch the real database; release builds do.
- Formula images: `UPSOLVEP_IMAGES=1` always asks the terminal, `=0` never does.

## Architecture

```
ui ──> app ──> db ──> SQLite
 │      │       │
 └──────┴───────┴──> model
```

Each layer calls only the ones below it. `src/error.rs` and `src/paths.rs` are
shared and belong to no layer. Details (module map, rendering, keys) are in
`docs/architecture.md`; update it when the structure changes.

### model (`src/model/`)

- Plain data, no I/O: no rusqlite, no ratatui, nothing else from the crate.
- Make invalid states unrepresentable: an enum instead of a flag plus an `Option`,
  a newtype instead of a bare `i64` / `u32` with a comment explaining it.
- Ids are typed (`Id<T>`, `IdSet<T>`): an id of one entity never fits where
  another is expected.
- What the user edits is separate from what is stored: a fields type (no id) for
  create and forms, the stored type (id + fields) for loads and updates; an update
  takes only id + fields when the database sets the rest (a note's times). No
  `id == 0`.
- Storage details (column values, `ToSql` / `FromSql`, enum discriminants) live in
  `db/`, not here.
- No validation that duplicates the schema (empty names, uniqueness): the schema
  rejects it and `db` returns a typed error.
- Rules that only touch data (e.g. the filter's checkbox tree) live here as methods,
  with unit tests next to them.

### db (`src/db/`)

- One module per entity, one operation per function: `db::<entity>::<verb>`.
- Functions: `load` (all / filtered), `get` (one by id), `create`, `update`,
  `delete`; variants add a suffix (`load_saved`, `get_default`); a single-column
  update is `set_<field>`.
- SQL names: tables singular `snake_case`, foreign keys `<table>_id`, junction
  tables `<owner>_<other>`, indexes `<table>_<column>`.
- Functions take `&Connection`; writes that touch several tables take
  `&mut Connection` and run in one `conn.transaction()`.
- `create` takes the fields type and returns the new id; it never mutates its input.
- SQL uses `?` placeholders and `params![]`, never `format!` with values. Dynamic
  SQL builds its text and values together, so they cannot get out of sync.
- `prepare_cached` for queries that run repeatedly; one row by id is
  `query_row(..).optional()?`, with `None` → `NotFound`.
- Sorting is done in SQL (`ORDER BY`), not in Rust.
- Junction tables go only through `links.rs`.
- Tables are `STRICT`; constraints (`NOT NULL`, `CHECK`, `UNIQUE`, foreign keys)
  live in `schema.sql`, not in Rust checks.
- Seed data is upserted by `name` on every startup: adding an entry is safe;
  renaming or removing one needs a migration.

### app (`src/app/`)

- `App` holds the state in private fields: `ui` reads it through accessors and
  changes it only through actions; it cannot reach the connection.
- Actions are `impl App` blocks split by area (`problems.rs`, `notes.rs`,
  `filters.rs`), named as verbs: `save_problem`, `toggle_solved`, `delete_selected`.
- Actions return `Result<T>`; outcomes the UI must report are values, not text
  (e.g. `Saved { hidden: bool }`). No user-facing strings in `app`.
- Every action: write through `db`, then reload what changed. Build new state
  aside and replace it only after the write succeeded.
- After a reload the cursor stays on the same item if it is still listed,
  otherwise on the same row, clamped.
- `App` knows nothing about the screen: no scroll, layout or focus.

### ui (`src/ui/`)

- `views/` screens, forms and popups; `widgets/` reusable pieces (picker, text
  input, key bar); `render/` markdown, LaTeX, formulas, text width.
- Immediate mode: every frame redraws everything from `App`; views keep only
  screen state (scroll, focus, the edited copy).
- `handle_key` returns an outcome (`Outcome<Modal>`, `Step`); it never
  opens a popup or touches the terminal. The loop that owns the terminal acts
  on it, so all key handling is testable without one.
- Modals run their own loop and redraw what is underneath first, through a
  `background` closure.
- Modals edit a clone (problem, note, filter); nothing changes in `App` until
  the user saves.
- All user-facing text lives here, except the reason for a `crate::Error`.
  `ui::message` is the one place that turns an `Error` into a message: what
  failed ("Cannot save the filter"), or what was done when a reload fails
  after a write, then the error's `Display` from `src/error.rs`. That part
  says why ("a filter with that name already exists"). `main` prints the same
  `Display`.
- Text widths are measured in terminal columns (`text::width`), never `len()`.

## Code Style

- `cargo fmt` defaults; no `rustfmt.toml`. Clippy clean with `-D warnings`.
- Names: types `UpperCamelCase`, functions and modules `snake_case`, functions as
  verbs (`load`, `toggle_solved`), booleans as questions (`is_default`, `has_selection`).
- Name length follows scope: short names (`p`, `i`, `|t|`) only in a few lines or a
  closure; anything that lives longer says what it holds (`visible_rows`,
  `keep_id`), never `tmp`, `data`, `res`, `aux`, `val`.
- Every module starts with a `//!` comment saying what it holds; every `pub` item
  has a `///` comment saying what it does, not how.
- Comments explain why, not what. Mark fallbacks and non-obvious choices.
- Small functions, one job each. A file past ~800 lines of code (tests not
  counted) is a sign to split it.
- Imports: `std`, then external crates, then `crate::`, in separate groups.
- No `unsafe` (`#![forbid(unsafe_code)]`). No new dependency without asking.
- Plain English in docs, comments and messages: short sentences, no jargon.

## Error Handling

### One error type

- All fallible code below the UI returns `crate::error::Result<T>`, using the single
  `Error` enum in `src/error.rs`, derived with `thiserror`. No `anyhow`, no
  `Box<dyn Error>`: callers must be able to `match` on what went wrong.
- Variants describe what went wrong for the user, not the library that failed:
  `NotFound`, `Duplicate`, `EmptyField`, `InvalidLink`, `DefaultFilter`, ...
  Library errors are wrapped (`Db`, `Io`) and keep their `#[source]`.
- Add context where the user needs it to act, e.g. `Open { path, source }` when the
  database cannot be opened. A message that names no file or entity is incomplete.
- Map SQLite constraint failures to typed variants in one place (`src/error.rs`),
  using the extended codes (UNIQUE, CHECK, NOT NULL, FOREIGN KEY). Callers never
  inspect `rusqlite` errors themselves.

### Per layer

- **model**: no I/O, so it does not return `Error`. Invalid states are prevented by
  the types (see Architecture → model), not checked at runtime.
- **db**: propagate with `?`. Every write that touches several rows runs in one
  transaction (dropped without `commit()` = rolled back). An update or delete that
  matches no row returns `NotFound`; never succeed silently.
- **app**: actions return `Result` to the UI. On error the state stays exactly as it
  was before the action. Only reloads after a successful write may fail on their own,
  and they report that failure rather than hide it.
- **ui**: turns an `Err` into the message line, as an error (not an info message), and
  keeps the form or editor open with the user's input. Only terminal errors (draw,
  read key, restore) propagate up to `main`.
- **main**: restores the terminal, then prints `upsolvep: <error>` to stderr once and
  exits with failure.

### Never

- `unwrap()` outside tests. Use `?`, or `expect("why this cannot fail")` for real
  invariants. Enforced by `clippy::unwrap_used` (tests are allowed).
- `panic!`, `todo!`, `unimplemented!` in production code.
- `println!` / `eprintln!` / `dbg!` while the TUI is running: output corrupts the
  screen. Enforced by `clippy::print_stdout`, `print_stderr`, `dbg_macro`
  (allowed only in `main.rs` and tests). If logging is added, it goes to a file.
- Discarding an error with `let _ =` or `.ok()` without a comment saying why that is
  safe (e.g. removing a temp file in `Drop`, falling back to plain text for a formula).
- Overwriting an error message with an info message in the same action.
- Losing user input on an error path. If the edited text cannot be saved, keep it
  (keep the editor open, or keep the temp file and show its path).
- Showing raw library text as the whole message ("UNIQUE constraint failed:
  filter.name"). Show what happened and what to do; the source stays in the error.

### Fallbacks

- Optional features (formula images, terminal capability detection, LaTeX to Unicode)
  degrade quietly to plain text: they must never block the UI or show an error.
  Mark each fallback with a short comment.

### Docs and tests

- Every `db` and `app` function that returns `Result` has an `# Errors` section in
  its doc comment listing the variants it can return.
- Every error path has a test: the right variant comes back, the state did not change
  (`is_autocommit()`, row counts), and the message the user sees.

## Testing

- Tests live at the end of the file they test (`#[cfg(test)] mod tests`), so they
  can reach private functions. When the whole file, tests included, would pass
  ~800 lines, they move to `<module>/tests.rs` (`#[cfg(test)] mod tests;`):
  still a child module, with the same access. Details and helpers: `docs/testing.md`.
- Every change comes with tests; a bug fix starts with a test that fails.
- Names say the behaviour: `create_is_atomic`, `esc_clears_search_before_cancelling`.
- Never touch real data: `db::open_in_memory()` per test (schema + seed), temp
  directories for files. Tests stay independent and run in parallel.
- Ids come from the seed or from `create`, never hard-coded.
- **db**: cover invalid data, missing ids, and all-or-nothing writes
  (row counts, `conn.is_autocommit()`).
- **app**: call actions as the UI would and check the resulting state.
- **ui**: key handling through the returned outcome; drawing on `TestBackend`,
  asserting short stable pieces of text, not whole screens. Tests may print the
  screen (`println!` is allowed in tests only).
- `unwrap()` is fine in tests.

## UI Conventions

- Keys: vim and arrows both (`j/k` `↑↓`, `g/G` `Home/End`). `q` quits from a
  screen's top level and backs out one level otherwise; `Esc` closes or backs out,
  never quits; `Ctrl-C` works like `Esc` in every popup and quits from a screen.
- `Ctrl-S` saves, but never as the only way: closing with changes asks
  (`y` save, `n` discard, any other key keeps editing).
- Destructive actions ask first (`y` confirms, any other key cancels).
- Other `Ctrl` / `Alt` keys outside text fields are ignored.
- Every list that pops up searches with `/`.
- The key bar shows the keys for what has focus; a new key goes in the key bar,
  `README.md` and `docs/architecture.md` (Keys).
- Selected row: `▸` in the first column plus the selection background, so it
  stays visible without colours (`NO_COLOR`, monochrome).
- Colours come from `theme.rs` only; no colour literals in views. A library that
  needs its own colour format names the theme colour it copies.
- Every screen has a minimum size and shows a message below it, never a broken
  layout. Empty lists say what to do (`a add`).
- Messages: one line in the key bar, errors in red, lasting one key.

## Data Safety

- The user's database is the one thing that cannot be rebuilt. Development and
  tests never open it: debug builds use `upsolvep-dev/`, tests use in-memory
  databases.
- No change to an existing table without a migration. Until the migration step
  exists (`PRAGMA user_version`, numbered steps), schema changes are limited to
  new tables and indexes.
- A migration backs up the file first, runs in one transaction, and has a test
  that migrates a database from the previous version.
- Seed changes follow the db rules: add or change values freely; rename or
  remove only with a migration.
- Never delete or overwrite user data silently: deletes ask first, and links go
  with `ON DELETE CASCADE` only where the schema says so (notes survive).
- Files the app writes (database directory, temp files for `$EDITOR`) are private
  (`0700` / `0600`).

## After Each Step

1. `cargo fmt`
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo test`
4. Docs updated where the step changed them: `README.md` (features, keys),
   `docs/architecture.md`, `docs/testing.md`, `docs/scope.md`.
5. Run the `reviewer` agent on the diff; fix or answer each finding.
6. Report: what changed, test results, anything skipped or left for later.

Steps 1–3 must pass; a step with failing checks is not done.
