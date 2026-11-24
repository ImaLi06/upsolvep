# Refactor plan

Goal: bring the code in line with `CLAUDE.md` without breaking it.
Order is bottom-up (`error` → `model` → `db` → `app` → `ui`): each layer only
calls the ones below, so fixing a lower layer first means the upper ones only
need their call sites updated.

## Rules for every step

- One step = one commit (`<area>: <change>`), so `git revert` undoes it alone.
- After each step: `cargo fmt`, `cargo clippy --all-targets -- -D warnings`,
  `cargo test`, `reviewer` agent. Not done until all pass.
- Moving code and changing code are separate commits.
- No feature work from `PENDING.md` mixed in.
- No change to existing tables in `schema.sql` without a migration (R3.1).

## R0. Safety net

- Starting point: clean tree, 205 tests pass.
- Add tests where coverage is thin before touching that code:
  `db/links.rs` (0), `app/mod.rs` (2), `ui/header.rs` (2).
- Touches: tests only.

## R1. Error type (`src/error.rs`)

Every layer returns it, so it goes first.

- **Decide first:** `CLAUDE.md` says `thiserror`, but it is not a dependency
  (`Display` is hand-written). Add it (new dependency, needs approval) or
  change the rule.
- Add typed variants: `Duplicate`, `EmptyField`, `InvalidLink`, ...
- Map SQLite constraint errors (extended codes: UNIQUE, CHECK, NOT NULL,
  FOREIGN KEY) to them here only; replace `is_constraint()`.
- Add `Open { path, source }` for when the database cannot be opened.
- Library errors (`Db`, `Io`) keep their `#[source]`.
- Compile errors at match sites show what to update in the upper layers.
- Touches: `error.rs`, callers that match on errors.

## R2. Model (`src/model/`)

- No I/O, no rusqlite/ratatui imports.
- Newtypes instead of bare `i64` / `u32`; enums instead of flag + `Option`.
- Typed ids (`Id<T>`, `IdSet<T>`) everywhere.
- Fields type (no id) for create and forms; stored type (id + fields) for
  loads and updates. No `id == 0`.
- No validation that duplicates the schema.
- Data-only rules as methods with unit tests next to them.
- One type per commit: changes ripple into `db`, `app` and `ui`.

## R3. Database (`src/db/`)

- Names: `db::<entity>::<verb>` (`load`, `get`, `create`, `update`, `delete`,
  `set_<field>`, suffixed variants).
- `create` takes the fields type, returns the new id, never mutates input.
- Writes touching several tables: `&mut Connection` + one transaction.
- Update or delete matching no row → `NotFound`.
- `query_row(..).optional()?` for one row; `prepare_cached` for repeated queries.
- `?` placeholders + `params![]`; dynamic SQL builds text and values together.
- Sorting in SQL (`ORDER BY`); junction tables only through `links.rs`.
- `# Errors` section on every function returning `Result`.
- Tests: invalid data, missing ids, all-or-nothing writes (row counts,
  `is_autocommit()`).
- Biggest files: `problem.rs` (509), `filter.rs` (384).

### R3.1 Migrations (only if the refactor needs a schema change)

- Separate step, before any table change: `PRAGMA user_version`, numbered
  steps, backup the file first, one transaction, a test migrating from the
  previous version.

## R4. App (`src/app/`)

- Connection stays private.
- Actions are verbs, split by area, return `Result<T>`.
- Outcomes are values (`Saved { hidden: bool }`), no user-facing strings.
- Write through `db`, then reload; build new state aside, swap only on success.
- On error the state is unchanged; a failed reload is reported, not hidden.
- Cursor stays on the same item after a reload, else same row, clamped.
- No screen state (scroll, layout, focus).
- `# Errors` docs; tests call actions like the UI and check the state.
- Small layer (~750 lines).

## R5. UI (`src/ui/`)

### R5.1 Move files only

Change only `mod` / `use` lines, one commit:

- `views/`: `problems_view`, `notes_view`, `filter_view`, `problem_form`,
  `note_editor`, `note_popup`, `popup`
- `widgets/`: `picker`, `text_input`, `keybar`, `header`
- `render/`: `markdown`, `latex`, `formula`, `text`
- Shared helpers (`theme`, `time`, `external`) stay in `ui/`.
- Update the module map in `docs/architecture.md`.

### R5.2 Clean up, one file per commit

- Split files near or past ~800 lines: `note_editor.rs` (928),
  `markdown.rs` (790), `problems_view.rs` (782).
- `handle_key` returns an outcome; never opens popups or touches the terminal.
- Modals edit a clone and redraw the background first.
- One place turns an `Error` into a message; errors in red, never replaced
  by an info message; user input kept on error.
- Colours only from `theme.rs`; widths with `text::width`, never `len()`.
- Keys follow UI Conventions (`q`, `Esc`, `Ctrl-C`, `Ctrl-S`, `/` search).
- Minimum size message; empty lists say what to do.
- Tests: key handling via outcome, drawing on `TestBackend`.

## R6. Docs

- Update as each step changes them: `README.md`, `docs/architecture.md`,
  `docs/testing.md`, `docs/scope.md`.
- Delete this file when done.
