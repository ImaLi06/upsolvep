# upsolvep — Testing

## Running

```sh
cargo test                          # everything
cargo test db::                     # one layer (module path prefix)
cargo test db::problem::            # one module
cargo test load_with_filters        # tests whose name contains this text
cargo test draws_ -- --nocapture    # also print what the tests print
```

Tests never touch the real data: database tests use in-memory databases;
the `paths` tests and the `db::open` tests use temporary directories.

Before committing:

```sh
cargo fmt
cargo clippy --all-targets -- -D warnings   # also lints the tests; warnings fail
cargo test
```

`cargo test` and `cargo clippy` do not rebuild `target/debug/upsolvep`.
To try the program after a change, use `cargo run` (or `cargo build` first).

## Where tests live

Each file ends with its own tests:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn something_specific() { ... }
}
```

`#[cfg(test)]` compiles the module only for `cargo test`. Being a child
module, it can test private functions too (`db::problem::load_query`,
`paths::db_file_in`, the pickers' cursor logic, ...).

When the tests would make a file longer than ~800 lines, they go in a file
of their own, next to it: `views/note_editor.rs` ends with

```rust
#[cfg(test)]
mod tests;
```

and the tests are in `views/note_editor/tests.rs`: a `//!` line, then
the imports, `use super::*;` among them. It is the same child module, only in another file, so it
reaches the same private items.

| Layer            | What the tests cover |
|------------------|----------------------|
| `paths`          | Directories created (also missing parents), private mode `0700`, dev directory in debug builds |
| `model`          | `Id` (copied and compared by value whatever the entity), `IdSet` (no duplicates, order kept, equality ignores order), `find`, `FilterStatus` cycle, selection equality (order ignored), every checkbox-tree rule and `normalize` |
| `db`             | `Id` to and from SQLite (NULL is `None`, text is rejected); platform colours into `Rgb` (out of range is rejected, not cut); note times out of `Timestamp`'s range are an error; opening a file (again, not a database, a directory: the error names the path and the file is left as it was); foreign keys on and enforced, `STRICT` types, schema applied twice; seed (counts, no writes on a second run, updates in place, default filter left alone); every repository function, including invalid data, missing ids and all-or-nothing transactions; the filtered problem list; problem names whatever the filter |
| `app`            | Startup state, cursor rules (kept on a saved problem, next row after a delete, clamped), the error variant for invalid data and missing ids (state unchanged), reloads that fail after a write (`Done::stale`), filter lifecycle (save as, activate, edit, delete the active one), notes (save new and edited, invalid ones, cursor, delete, the notes of a problem, a renamed or deleted problem reaches its notes) |
| `ui`             | the message line (what failed, then why; a failed reload after a write; info never replaces an error), `fit` / `width` / `wrap_columns` / `wrap_spans`, Markdown (every block and inline style, wrapping with indentation, kept newlines, narrow tables, inline and display formulas), LaTeX to Unicode (symbols, functions, scripts and their fallbacks, structures, display layouts, the touch-ups, nothing lost on unknown or broken formulas), colour mapping, local dates in a fixed time zone, header tabs (active one reversed), key bar (a narrow bar keeps the last hint), key tables (every action has one row, no key in two rows), the help (`?` opens the page for the focused part on each screen, also with Shift; sections in order with keys in one column; scrolling stops at the end; closing keys; drawn at 80×24 and at the minimum size, nothing below it; `? help` last in the key bar, and a narrow reading bar keeps the way back and the help), text field editing and scrolling, picker cursor, ticks and search (headers kept, ticks kept, Esc clears before cancelling), popups, forms and filter popup key handling (Esc and Ctrl-C cancel or close), the "too small" message (clears the screen, nothing drawn at the minimum; the problem form and filter popup show it below their own minimum and fit at it; popup hints cut to the width keep the last one), the problem form (Esc without changes closes, with changes in any field asks, text typed and erased is not a change; the same in the new contest form), switching screens (`1` / `2` / `Tab`, Ctrl-C quits from any), the note editor (typing, saving, empty title, unsaved changes, moving between fields, links saved and counted as changes, every problem in its picker, body kept exactly, wrapping, the live preview wide, narrow and following the cursor, Ctrl-E and the body replaced by the edited one), the user's editor (which one, the text back exactly, a line added, the temporary file private and removed, kept when the edit cannot be read or the editor fails after changing it (not for a different final newline), with its whole path in a popup, failing or missing editors, the file kept and named when the terminal cannot be taken back), the notes panel (shown from 20 rows, `n` in and out, `q` backs out, focus back when the notes are gone, `n` without notes or without the panel), hiding topics (`t` hides and shows them in the list and the details, the list columns stay in place, ignored in the notes panel), the note popup (scrolling stops at the end of the wrapped text, closing keys), reading a note on the notes screen (Enter in, j/k scroll instead of moving, the position on the border, from the top again for another note, wide and narrow), formula images (off until the terminal shows them, rejected formulas without one, which terminals are asked and `UPSOLVEP_IMAGES`, made once and forgotten, rows reserved under the Unicode text, too wide stays text, cut by an edge stays text, moved down under a header), and what each screen draws (including the `▸` on the selected row, the problems and notes screens wide and narrow, a narrow problem list without its topic column, the details alone on a narrow screen (`l` in only when narrow, their keys, the notes panel under them and back to them, back to the list when widened or when no problem is left, the focus following the panel on resize), and empty states) |

## Database tests

Every test opens its **own** fresh database, so tests are independent and can
run in parallel (the default):

```rust
let conn = db::open_in_memory().unwrap();     // schema + seed applied
```

`open_in_memory` exists only in test builds. Helpers:

- `crate::paths::tests::TempDir::new("name")` makes an empty directory under
  the system temp dir, removed on drop. The name must be unique among tests,
  since they run in parallel.

- `db::testing::query_int(&conn, "SELECT count(*) FROM problem")` runs a
  query that returns one integer: counts, a stored status...
- `db::testing::query_id(&conn, "SELECT min(id) FROM topic")` does the same
  for an id; the entity comes from the type it is stored in
  (`let t: Id<Topic> = query_id(...)`).
- `db::testing::unknown()` is an id that no row has, of any entity: for
  missing rows and links to nothing.
- Data rejected by the schema is asserted by its variant and entity:
  `assert!(matches!(err, Error::EmptyField { entity: Entity::Note, .. }), "{err:?}")`.
  `src/error.rs` has a test for each SQLite code it maps.
- `conn.is_autocommit()` is false while a transaction is open: tests of
  failed writes check it to prove nothing was left half done.
- Ids for valid data come from the seed rather than being hard-coded:
  `SELECT min(id) FROM platform`, `SELECT max(id) FROM topic`, ...

Bigger repository tests build a small `Setup` struct (connection + seeded ids)
with helper methods (`problem("name")`, `count("table")`), so each test
states only what is specific to it:

```rust
#[test]
fn create_is_atomic() {
    // The problem row is valid but its second topic is not.
    let mut s = setup();
    let mut p = s.problem("Half valid");
    p.topic_ids = [s.topic_a, unknown()].into_iter().collect();

    let err = create(&mut s.conn, &p).unwrap_err();
    assert!(matches!(err, Error::InvalidLink { .. }), "{err:?}");
    assert_eq!(s.count("problem"), 0);
    assert!(s.conn.is_autocommit(), "no transaction left open");
}
```

## App tests

`App::new(db::open_in_memory().unwrap())` gives an app on a fresh database.
The helpers in `app::tests` (`app()`, `problem(&app, name)`) are shared with
`app::problems`, `app::filters` and `app::notes`. Actions are called as the UI
would and the test checks the resulting state: `app.problems`, `app.cursor`,
`app.filter`, `app.notes` (the fields: these tests are child modules of `app`;
UI tests use the accessors, `app.problems()`). An action that returns
`Result<Done<T>>` is checked with `.unwrap().fresh()`, which also asserts
that no reload failed; error paths match the variant
(`matches!(r, Err(Error::Duplicate { .. }))`). A broken table
(`DROP TABLE problem`) makes a reload fail after the write.

The UI cannot reach the database, and neither can UI tests: they check
everything through `App`; notes for a test are stored with `app.save_note`.
They cannot write to `App`'s fields either (private): the cursor moves with
`move_cursor` / `move_note_cursor`. To force an error, a UI test either
puts an id that no row has (`db::testing::unknown()`) in the copy being
edited or passes it to an action, or deletes a row behind the app's back
with `app::testing::delete_stored_problem` or `delete_stored_filter`: `App`
still has the problem or filter, and the next action that needs the row
fails.

## Screen tests

ratatui's `TestBackend` is a terminal in memory. Drawing a frame on it and
reading its cells shows exactly what the user would see:

```rust
let mut terminal = Terminal::new(TestBackend::new(100, 16)).unwrap();
terminal.draw(|frame| view.draw(frame, &app, &message)).unwrap();

let buffer = terminal.backend().buffer();
let screen: String = (0..16)
    .map(|y| (0..100).map(|x| buffer[(x, y)].symbol()).collect::<String>())
    .collect::<Vec<_>>()
    .join("\n");
assert!(screen.contains("Default · all · 3 shown · 1 solved"));
```

- Assert on short, stable pieces of text (a title, a row, a hint), not on the
  whole screen.
- Styles can be checked through the cell too
  (`buffer[(x, y)].modifier.contains(Modifier::REVERSED)` finds the text
  field's cursor).
- The screen tests print the frame; run them with `-- --nocapture` to look at
  it.
- Icons from icon fonts may print as nothing in some terminals; in the buffer
  they still take their column.

## Key handling tests

Keys are tested without a terminal because no `handle_key` opens anything by
itself: it changes state and returns what should happen next
(`Outcome<Modal>` on the screens: `Stay`, `Open(modal)` or `Quit`; `Step`
in forms and the filter popup,
`picker::Outcome` in pickers).

```rust
let d = KeyEvent::from(KeyCode::Char('d'));
assert_eq!(view.handle_key(&mut app, &mut message, d), Outcome::Open(Modal::ConfirmDelete));
assert_eq!(app.problems().len(), 3, "nothing deleted before the answer");

let ctrl_s = KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL);
assert_eq!(form.handle_key(&mut app, &mut message, ctrl_s), Step::Close { saved: true });
```

When a step needs an answer from a popup, the test calls what the loop would
do after that answer (e.g. `fv.delete_selected(&mut app, &mut message)` after "y").

## Not covered by `cargo test`

The modal loops themselves (`ui::run`, `popup::confirm`, `popup::unsaved`,
`popup::prompt`, `picker::single` / `multi`, `problem_form::run`,
`filter_view::run`, `note_editor::run`, `note_popup::show`) read the
real keyboard, so unit tests cannot drive them. They are thin: draw, read a
key, call a tested `handle_key`. Check them by running the program.

### By hand, with real data

Copy the real database into the development one (the real file is opened
read-only) and run the debug build, which only uses the development copy:

```sh
sqlite3 "file:$HOME/.local/share/upsolvep/problems.db?mode=ro" \
  ".backup $HOME/.local/share/upsolvep-dev/problems.db"
cargo run
```

### Scripted, in a pseudo-terminal

`script` runs the program in a pseudo-terminal, so keys can be piped in. With
`XDG_DATA_HOME` pointing to a temporary directory it uses a throwaway
database:

```sh
cargo build
tmp=$(mktemp -d)
( sleep 1; printf 'a'; sleep 0.3; printf 'New problem'; sleep 0.3
  printf '\x13'; sleep 0.3; printf 'q' ) |                 # \x13 = Ctrl-S
  XDG_DATA_HOME=$tmp script -qec "stty cols 120 rows 30; target/debug/upsolvep" /dev/null
sqlite3 "$tmp/upsolvep-dev/problems.db" "SELECT id, name FROM problem"
```

Then check the result in the database with `sqlite3`. The sleeps give the
program time to draw between keys.

Things to know when reading such a run:

- To read what was drawn, keep the output (`script ... run.log` instead of
  `/dev/null`) and strip the escape sequences:
  `perl -pe 's/\e\[[0-9;?]*[ -\/]*[@-~]//g' run.log`. ratatui only writes the
  cells that changed, so a text that was already on screen, or a space over a
  blank cell, does not show up again: search for words, not whole lines.
- `script` does not answer the terminal's questions (such as "where is the
  cursor?"). Code that asks fails there and may fail on a slow terminal too:
  don't ask.
- Formula images are only tried in terminals known to show them (see
  `formula::worth_asking`); `script` inherits your `TERM`, so from Kitty
  set `UPSOLVEP_IMAGES=0`, or the app asks through `script`, the answer
  may not come back, and the question's reader can take the first keys
  piped in.
- Image tests use `formula::enable_for_test()`: images drawn as half blocks
  (`▀▄`), which `TestBackend` can show. Real images can only be checked by
  hand, in Kitty or another terminal that shows them.
- The note editor's Ctrl-E (`\x05`) runs `$EDITOR`. Point it to a script that
  changes the file and exits, e.g. `printf 'line\n' >> "$1"`, and set
  `VISUAL=` so it is the one used. `EDITOR=false` tests a failing editor.

## Conventions

- One behaviour per test, named after it: `delete_moves_to_next`,
  `default_filter_cannot_be_deleted`, `long_url_is_shown_whole_over_several_lines`.
- Minimal data: just the rows the behaviour needs (the checkbox-tree tests use
  a hand-made catalog of four topics in two categories).
- Prefer `assert_eq!` (it prints both values on failure) and add a message to
  `assert!` when the condition alone does not explain the intent.
- Check that failed operations change nothing: counts before and after, the
  stored row, `is_autocommit()`.
- A bug fix comes with the test that would have caught it.
