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

**Done** (`bbda3a6`..`5fd97b9`). Decisions:

- `db::filter::create(conn, name, &Selection)`: no `FilterFields` for now;
  ask the user again if it becomes necessary.
- `db::problem::get` and `db::note::get` are `#[cfg(test)]`: the app never
  loads one item by id. Drop the attribute if R4 needs one.
- No migration yet (the user will add it later). The names it would fix
  (`filter_id`, index names without `_id`) are listed as exceptions in
  `docs/architecture.md`.
- `# Errors` sections cover `pub` functions only; private helpers
  (`load_links`, `load_selections`) have none.

- Names: `db::<entity>::<verb>` (`load`, `get`, `create`, `update`, `delete`,
  `set_<field>`, suffixed variants).
- `create` takes the fields type, returns the new id, never mutates input.
- Writes touching several tables: `&mut Connection` + one transaction.
- Update or delete matching no row → `NotFound`.
- `query_row(..).optional()?` for one row; `prepare_cached` for repeated queries.
- Replace the test-only `get` helpers in `problem.rs` and `note.rs` with
  real `db::<entity>::get` (`optional()?` → `NotFound`); their tests then
  check db code, not the helper.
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

**Done** (`4e30a15`..`14e2b40`). Decisions:

- Writes return `Done<T> { value, stale }`: the write is kept, `stale` is
  the first reload that failed after it (every reload still runs).
- `App.message` and `quit` stay in `App` for now; only `ui` writes
  `message`. They move to `ui` in R5.2.
- `ui::message` is the one place that words errors and failed reloads.
- No test for "write succeeds, note reload fails" (or the problem list):
  the write uses the same tables, so they cannot be broken for the reload
  only. The stale path is tested for filters and for the notes reload
  after a problem save.

Left for R5.2:

- The filter popup closes and loses the edits when the final apply fails.
- After deleting the active filter, if the default cannot be loaded, the
  deleted filter stays active (documented on `delete_saved_filter`).

- Connection stays private.
- Actions are verbs, split by area, return `Result<T>`.
- Outcomes are values (`Saved { hidden: bool }`), no user-facing strings.
- Write through `db`, then reload; build new state aside, swap only on success.
- On error the state is unchanged; a failed reload is reported, not hidden.
- Cursor stays on the same item after a reload, else same row, clamped.
- No screen state (scroll, layout, focus).
- `# Errors` docs; tests call actions like the UI and check the state.
- Small layer (~750 lines).

Found during R3:

- `cycle_status` (`app/filters.rs`) changes `self.filter` first and undoes
  it on error; build the new state aside instead.
- User-facing strings still in `app`: `report("Cannot save the filter", ..)`,
  `"The name is empty or already used"` in `save_filter_as`. Move the
  wording to `ui`.
- `save_filter_as` returns `bool` and sets `self.message`; make it a
  `Result` / outcome.

## R5. UI (`src/ui/`)

**Done** (`6903e2c`..`d9dd16a`). Decisions:

- `Message` (error / info) lives in `Ui`, passed to the views; quit is
  `Outcome::Quit` from `handle_key`. `App` has neither.
- Forms don't check empty fields: the schema rejects them (`EmptyField`)
  and the form moves the focus to the field.
- Error wording: `ui::message` says what failed, the `Display` in
  `src/error.rs` says why (rule changed in `CLAUDE.md`).
- Tests of a file past ~800 lines go in `<module>/tests.rs`; the limit
  counts code only (rule changed in `CLAUDE.md`).
- Feature work moved to `PENDING.md`: Esc asks in the problem form (1),
  `/` search in the filter popup (4).

Left: a clearer message when deleting the active filter and the default
cannot load (needs a new `Error` variant: ask first).

### R5.1 Move files only

Change only `mod` / `use` lines, one commit:

- `views/`: `problems_view`, `notes_view`, `filter_view`, `problem_form`,
  `note_editor`, `note_popup`, `popup`
- `widgets/`: `picker`, `text_input`, `keybar`, `header`
- `render/`: `markdown`, `latex`, `formula`, `text`
- Shared helpers (`theme`, `time`, `external`, `message`) stay in `ui/`:
  every view uses `message`.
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

Found during R4:

- Move `message` and `quit` out of `App` into a `ui` value that records
  whether a message is an error or info (errors in red, info never
  replaces an error). Only `ui::message::report` / `info` and the views
  write `app.message` now, so only they change.
- Decide where error wording lives: `ui::message` adds "Cannot ...", but
  the reason ("the filter no longer exists") is the `Display` text in
  `src/error.rs`. Keep it, or move the wording fully into `ui`.
- The forms check empty fields before saving ("The name cannot be empty",
  "The title cannot be empty", "The contest name cannot be empty"); the
  schema rejects them too. They move focus to the field: keep or drop.
- A new action needs an `Action` variant in `ui/message.rs`, with both a
  `failed()` and a `done()` text.

Found during R5.1:

- `widgets/picker.rs` uses `views::popup::popup_frame`: a widget depends
  on a view. Move `popup_box` / `popup_frame` (or all of `popup.rs`) into
  `widgets/`.

Found during R5.2:

- Deleting the active filter when the default cannot be loaded says
  "Cannot delete the filter: database error: ..."; the delete was never
  tried. A variant saying the default could not be loaded would be
  clearer (new `Error` variant: ask first).

## R6. Docs

- Update as each step changes them: `README.md`, `docs/architecture.md`,
  `docs/testing.md`, `docs/scope.md`.
- Delete this file when done.
