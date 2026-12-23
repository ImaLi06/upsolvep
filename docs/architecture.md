# upsolvep — Architecture

## Layers

```
ui ──> app ──> db ──> SQLite
 │      │       │
 └──────┴───────┴──> model
```

| Layer   | Directory    | Job                                                              |
|---------|--------------|------------------------------------------------------------------|
| `ui`    | `src/ui/`    | Draws the state of `App` and turns keys into calls to app actions |
| `app`   | `src/app/`   | Global state and the actions the UI can trigger                   |
| `db`    | `src/db/`    | Opens the database; one repository per entity, one operation per function |
| `model` | `src/model/` | Plain data types and the filter's checkbox-tree rules              |

Rules:

- Each layer only calls the ones below it. `model` depends on nothing in the
  crate: no SQLite, no terminal code.
- The UI never sees the database, and never changes the state directly.
  `App`'s fields are private: `src/ui/` reads them through accessors and
  changes them only through actions; the compiler rejects anything else.
- `src/error.rs` (the error type) and `src/paths.rs` (where the database
  lives) are shared by everyone and belong to no layer.

Example, `space` on the main screen:
`ProblemsView::handle_key` → `App::toggle_solved` → `db::problem::set_solved`
(UPDATE) → `App::reload` (load the list again with the active filter) → the
next frame draws it.

## Startup

`main.rs`:

```
paths::db_file()     where the database lives (creates the directory)
db::open(&path)      foreign keys on, schema, seed
App::new(conn)       catalog, contests, default filter, saved filters, problems
ui::run(&mut app)    takes the terminal, runs until q, gives it back
```

Any error is returned with `?` up to `main`, which prints
`upsolvep: <error>` and exits with status 1. If the database cannot be
opened, the message names the file (`Error::Open`), e.g. `upsolvep: cannot
open the database <path>: database error: file is not a database`.
Everything is closed when it goes out of scope (`Drop`); there is no
explicit cleanup.

## Source layout

```
upsolvep/
├── Cargo.toml
├── docs/                    architecture, testing, scope, schema.puml
└── src/
    ├── main.rs              startup (see above)
    ├── error.rs             Error, Result<T>
    ├── paths.rs             database path (dev / release directories)
    ├── model/
    │   ├── mod.rs           re-exports; HasId trait + find(items, id)
    │   ├── id.rs            Id<T>: the typed database id of a T
    │   ├── id_set.rs        IdSet<T>: ids without duplicates, in insertion order
    │   ├── catalog.rs       Platform, Category, Topic, Rgb
    │   ├── contest.rs       ContestFields, Contest
    │   ├── problem.rs       ProblemFields, Problem
    │   ├── note.rs          NoteFields, Note
    │   └── filter.rs        Selection (+ checkbox tree), Filter, FilterStatus, CategoryTick
    ├── db/
    │   ├── mod.rs           open(), open_in_memory() (tests), testing helpers
    │   ├── schema.sql       tables and indexes, embedded with include_str!
    │   ├── id.rs            Id<T> to and from SQLite (ToSql / FromSql)
    │   ├── seed.rs          predefined platforms, categories, topics, default filter
    │   ├── links.rs         junction tables (problem_topic, saved_filter_*, note_*)
    │   ├── catalog.rs       load_platforms(), load_categories(), load_topics()
    │   ├── contest.rs       create(), load()
    │   ├── problem.rs       create(), get() (tests), load(filter), load_names(), update(), set_solved(), delete()
    │   ├── note.rs          create(), get() (tests), load(), update(), delete()
    │   └── filter.rs        get(), get_default(), load_saved(), set_selection(), create(), delete()
    ├── app/
    │   ├── mod.rs           App struct and accessors, Done, new(), cursor, reload(), testing helpers
    │   ├── problems.rs      toggle_solved, delete_selected, save_problem (Saved), create_contest
    │   ├── notes.rs         selected_note, notes_of, move_note_cursor, save_note, delete_selected_note
    │   └── filters.rs       cycle_status, apply_filter, activate_filter, save_filter_as,
    │                        delete_saved_filter
    └── ui/
        ├── mod.rs           run(): terminal setup, main loop, read_key(); Screen, Ui
        ├── theme.rs         colours, styles, rounded_box, platform colours, glyphs, shared widths
        ├── time.rs          timestamps as local dates (jiff)
        ├── message.rs       Message (error or info line); an action's error or failed reload as its text
        ├── external.rs      editing a text in the user's $EDITOR
        ├── keymap.rs        key tables: Binding, Section, action(), hints()
        ├── views/           screens, forms and popups
        │   ├── problems_view.rs problems screen: list, details, the problem's notes, keys
        │   │   └── keys.rs      key tables of the problem list, the details and the notes panel
        │   ├── notes_view.rs    notes screen: list, selected note (read and scrolled), keys
        │   │   └── keys.rs      key tables of the note list and reading a note
        │   ├── problem_form.rs  add / edit problem, new contest form
        │   ├── filter_view.rs   filter popup: checkbox tree + saved filters
        │   ├── note_editor.rs   full-screen note editor: title, links, ratatui-textarea body
        │   ├── note_popup.rs    one note, read-only, in a floating window
        │   ├── help.rs          the ? help: Page (rows from the key tables), show()
        │   └── popup.rs         confirm(), unsaved(), kept_file(), prompt()
        ├── widgets/         reusable pieces of the views
        │   ├── header.rs        top line: app name, screen tabs, summary
        │   ├── keybar.rs        bottom bar of shortcuts and the message
        │   ├── frame.rs         popup_box / popup_frame: a popup's centred box; hints()
        │   ├── text_input.rs    one-line text field
        │   └── picker.rs        single() / multi() choice lists with search; topic_items()
        └── render/          text to what the terminal shows
            ├── text.rs          width / fit / wrap_columns / wrap_spans: text by terminal columns
            ├── markdown.rs      Markdown to wrapped lines (pulldown-cmark) and image spots
            ├── latex.rs         LaTeX formulas to Unicode text (techxt)
            └── formula.rs       $$ formulas as images (RaTeX, ratatui-image)
```

Tests live next to the code they test (`#[cfg(test)] mod tests` at the end of
each file, or in `<module>/tests.rs` when they would make it too long); see
[testing.md](testing.md).

API documentation comes from the `//!` and `///` comments:
`cargo doc --open --document-private-items`.

## Data

| Entity                 | Created by | Notes                                          |
|------------------------|------------|------------------------------------------------|
| platform               | seed       | Read-only from the app                         |
| category               | seed       | Read-only from the app                         |
| topic                  | seed       | Read-only from the app; belongs to one category |
| contest                | user       | Created from the problem form when needed      |
| problem                | user       | Full CRUD                                      |
| saved_filter (default) | seed       | Exactly one row, always exists, never deleted  |
| saved_filter (named)   | user       | Create (from the current filter), activate, delete |
| note                   | user       | Full CRUD; optional links to topics and problems |

The schema is in `src/db/schema.sql` and drawn in [schema.puml](schema.puml).
Tables are `STRICT` (wrong types are rejected), booleans and enums are
`INTEGER` with a `CHECK`, and invalid data is left to the schema (`NOT NULL`,
`CHECK`, `UNIQUE`, foreign keys) instead of being checked in Rust.

### Database file

| Build                       | File                                          |
|-----------------------------|-----------------------------------------------|
| debug (`cargo run`, tests)  | `<data dir>/upsolvep-dev/problems.db` |
| release (installed binary)  | `<data dir>/upsolvep/problems.db`     |

`<data dir>` is `$XDG_DATA_HOME` or `~/.local/share` on Linux (from the
`dirs` crate; other systems use their own). The choice is made at compile
time (`cfg!(debug_assertions)` in `paths.rs`), so development never touches
the real data. The directory is created with mode `0700` on Unix.

Every connection turns on `PRAGMA foreign_keys` (it is off by default in
SQLite) and waits up to 2 s for a lock held by another process.

### Seed

Seed data lives in arrays in `src/db/seed.rs` and is applied on **every
startup**, in the same transaction as the schema:

- Upserts keyed by `name`
  (`INSERT ... ON CONFLICT(name) DO UPDATE ... WHERE <value changed>`), so a
  normal startup writes nothing.
- Adding an entry = appending a line to an array; it reaches existing
  databases on the next startup.
- Changing a non-key field (e.g. a colour) updates the existing row.
- Renaming creates a new row; removing a line deletes nothing. Both would
  need a one-off migration.
- Topics name their category; a typo fails `cargo test`
  (`every_topic_names_a_known_category`).

### Schema changes

`CREATE TABLE IF NOT EXISTS` does not alter tables that already exist. Changing
a table later needs a migration step (e.g. numbered by `PRAGMA user_version`),
which does not exist yet.

Some names predate the SQL naming rules. They stay until migrations exist,
since renaming them on existing databases needs a migration step:

- `saved_filter_category` and `saved_filter_topic` name their foreign key
  `filter_id`, not `saved_filter_id`.
- Indexes drop the `_id` of their column: `topic_category`, not
  `topic_category_id`.

`saved_filter_one_default` is not an exception: a partial unique index is
named after the rule it enforces, not a column.

## Model

- **Typed ids**: an id is an `Id<T>` (`Id<Problem>`, `Id<Topic>`, ...), so
  an id of one entity never fits where another is expected: passing a topic
  id where a category id goes does not compile. `Id::new(raw)` / `id.get()`
  convert from and to the stored integer; `db/id.rs` maps it to SQLite.
- **`HasId` + `find(&items, id)`**: every entity has a database id; `find`
  looks one up in a slice (`find(app.topics(), id)` → `Option<&Topic>`).
- **Optional values are `Option`**: a platform's colour, a category's icon, a
  contest's URL, a problem's contest. `NULL` in the database is `None`.
- **Fields vs stored**: what the user enters is a fields type without an id
  (`ContestFields`, `ProblemFields`, `NoteFields`), used to create and
  edited by forms; what is loaded is the stored type, the id plus its fields
  (`Problem { id, fields }`), also used to update. `create` takes the fields
  and returns the new id. A form keeps `Option<Id<_>>` next to the fields it
  edits: `None` for a new one. A note's update takes its id and fields only,
  since its times are set by the database. A filter's editable part is its
  `Selection`; `Filter { id, name, is_default, selection }` is the stored
  one. No type has an id 0 for "not stored yet".
- **`IdSet<T>`** is a list of `Id<T>` without duplicates that **keeps insertion
  order**. Order matters: a problem's topics are stored and shown in the order
  they were ticked, and the list shows the first one. Equality ignores order.

### Filters

A **selection** (`model::Selection`: status, categories, topics) says which
problems to show; a **filter** is a stored, named selection. Exactly one
filter is **active** at a time (`app.filter()`, a full copy; the database only
stores filters, not which one is active).

- On startup the **default** filter is active.
- **Activating** a saved filter makes it the active one.
- **Editing** (status, categories, topics) writes to whichever filter is
  active: the default, or the activated saved filter.
- **Deleting** the active saved filter makes the default active again.
- **Saving as** creates a new saved filter with the current selection.

A problem **matches** when its status matches and, if any category or topic
is selected, it has at least one selected topic or a topic inside a selected
category (selecting a category = selecting all its topics). Nothing selected
means no restriction by topic. See `load_query` in `src/db/problem.rs`.

In the filter popup, categories and topics behave like a **checkbox tree**
(`Selection::toggle_*` in `src/model/filter.rs`):

- Ticking a category ticks all its topics; unticking it unticks them.
- Ticking the last unticked topic of a category ticks the category.
- Unticking one topic of a ticked category unticks the category; its other
  topics stay ticked.
- A partly ticked category is shown as `[-]`.
- `/` searches the tree; ticks do not depend on what it shows, so ticking a
  category while searching also ticks its hidden topics.

**Canonical form**: a fully ticked category is stored as the category id
alone, a partly ticked one as its ticked topic ids alone.
`Selection::normalize` brings any selection read from the database to that
form; it never changes which problems it selects.

### Notes

A **note** has a title, a Markdown body (with LaTeX formulas) and optional
links to topics and problems (`note_topic`, `note_problem`, in the order they
were added).

- Notes are **independent**: deleting a linked problem or topic deletes only
  the link (`ON DELETE CASCADE` on the link tables); the note stays. Deleting
  a note deletes its links and nothing else.
- `created_at` / `updated_at` are Unix seconds set by SQLite (`unixepoch()`):
  both on create, `updated_at` on every update. The list is ordered by
  `updated_at`, most recent first. `db/note.rs` reads them into
  `jiff::Timestamp`; a stored value out of its range is an error.
- An empty title is rejected by the schema; an empty body is fine.
- On screen, dates are shown in the **local time zone** (`ui/time.rs`, with
  `jiff`): `YYYY-MM-DD` in the list, with the time in the note itself. The
  database keeps Unix seconds; only the UI formats them.

## Database layer

Conventions shared by `src/db/{catalog,contest,problem,filter,note}.rs`:

- Called as `db::<module>::<verb>`: `db::problem::load(&conn, &filter)`.
  `load*` returns a `Vec`, `get*` one item by id, plus `create`, `update`,
  `delete`.
- Every function returns `Result<T>` (`src/error.rs`):
  - `Error::NotFound { entity }`: no row with that id (detected with `optional()` on
    reads and with the number of changed rows on writes).
  - Data rejected by the schema comes back as a typed variant that names
    the `Entity` being saved (problem, contest, note, filter):
    `Duplicate` (UNIQUE), `EmptyField` (NOT NULL, or a
    `CHECK (<column> <> '')`), `InvalidLink` (foreign key) and `Invalid`
    (any other CHECK). Each write maps its errors with
    `.map_err(Error::on(Entity::Problem))?`; `src/error.rs` is the only
    place that reads SQLite's codes. The SQLite error stays as the source.
  - `Error::DefaultFilter`: an attempt to delete the default filter.
    (`Error::LoadDefault` comes from `app`, see `delete_saved_filter`.)
  - Each function lists the variants it can return in an `# Errors` section
    of its doc comment.
- `create` returns the new id; it does not modify its argument.
- Writes that touch more than one table (a row and its junction rows) run in
  one transaction and take `&mut Connection` (required by
  `conn.transaction()`). If anything fails, `?` returns before `commit()` and
  dropping the transaction rolls it back: all or nothing. Single-statement
  writes and reads take `&Connection`.
- Junction tables go through `links.rs`: each repository declares a
  `const Links<Owner, Linked> { insert_sql, load_sql, load_all_sql,
  delete_sql, entities }` (e.g. `Links<Problem, Topic>`, so owner and linked
  ids cannot be swapped) and calls `insert` / `load` / `load_all` / `replace`
  (replace = delete the old rows, insert the new ones). Loads `ORDER BY
  rowid`, which follows insertion order. `load_all` returns the links of every
  owner at once: the lists (`problem::load`, `note::load`,
  `filter::load_saved`) use it, so they take one query per junction table,
  not one per item. Statements are `prepare_cached`.
- Queries that reload a list after a write (`contest::load`, `note::load`,
  `filter::load_saved`, `problem::load_names`) are `prepare_cached` too.
  `problem::load` is not: its text changes with the filter. Catalog and seed
  queries run once and use plain `prepare`; one item by id uses `query_row`.
- The statement cache holds 32 (`STATEMENT_CACHE` in `db/mod.rs`), enough
  for every cached statement; rusqlite's default of 16 is not.
- Sorting comes from SQL (`ORDER BY name COLLATE NOCASE`, contests newest
  first).
- The filtered problem list is built by `load_query`, which writes the SQL and
  the list of values for its `?` placeholders together, so they cannot get out
  of sync. It uses `EXISTS` (not `JOIN`) so a problem matching several topics
  appears once.
- `FilterStatus` implements rusqlite's `ToSql` / `FromSql` in
  `src/db/filter.rs` (stored as 0 / 1 / 2). A value outside that range is a
  read error, never an invalid enum. Keeping these `impl`s in `db/` keeps
  `model/` free of rusqlite.

## Application layer

`App` (`src/app/mod.rs`) holds the state in private fields. Each one except
`conn` has a read accessor with the same name (`app.problems()`,
`app.cursor()`); the lists are lent as slices:

| Field                                   | Contents                                  |
|-----------------------------------------|-------------------------------------------|
| `conn` (no accessor)                    | the database connection                    |
| `platforms`, `categories`, `topics`     | the catalog, loaded once                   |
| `contests`                              | reloaded after one is created              |
| `filter`, `default_filter_id`           | the active filter, and the default's id    |
| `saved_filters`                         | saved (non-default) filters, by name       |
| `problems`, `cursor`                    | problems matching the active filter; selected row |
| `problem_names`                         | name of every problem by id, also the hidden ones (notes show their linked problems) |
| `notes`, `note_cursor`                  | every note, most recently edited first; selected row |

Actions are split by topic into `problems.rs`, `filters.rs` and `notes.rs` (separate
`impl App` blocks; as child modules of `app` they can use the private
fields). Every action follows the same pattern:

1. Call the repository.
2. On error, return it (`Result`) and leave the state as it was. `app` has
   no user-facing text: `ui::message` turns the error into the message line,
   e.g. "Cannot save the filter: a filter with that name already exists"
   (what failed from `ui::message`, why from the error's `Display` in
   `src/error.rs`).
3. On success, reload what changed and return `Done { value, stale }`: the
   write is kept even if a reload fails, and `stale` holds that failure so
   the UI reports it. Every reload runs; `stale` is the first that failed.

`save_problem` returns `Done<Saved>`: `Saved { id, hidden }` says whether
the active filter hides the saved problem, so the UI can say so.

Reloads load everything first and change the state only if it all loaded.
`reload(keep_id)` keeps the cursor on that problem if it is still listed;
otherwise it keeps the cursor's row, clamped to the new length (so after a
delete the next problem is selected). `reload_notes(keep_id)` does the same
for the notes and also reloads `problem_names`; it runs after a note is
saved (cursor on it) or deleted, and after a problem is saved or deleted (a
rename, or links gone with it; the cursor stays on the selected note).

Actions that build a new value (`apply_filter`, `cycle_status`) build it
aside and replace the state only after the write succeeded.
`activate_filter` writes nothing: it loads the filter and its problems, and
replaces both only if both loaded. `apply_filter` writes nothing if the
selection did not change.
`delete_saved_filter` on the active filter loads the default and its
problems first, and deletes nothing if they cannot be loaded
(`Error::LoadDefault`, with the cause as its source), so the active filter
is never one that no longer exists.

`App` knows nothing about the screen: the list's scroll position belongs to
the UI.

## UI

### Rendering

- **Immediate mode:** every frame redraws the whole screen from `App`
  (`terminal.draw(|frame| ...)`); ratatui compares it with the previous frame
  and sends the terminal only what changed.
- **Terminal setup** (`ratatui::try_init` in `ui/mod.rs`): raw mode (keys one
  by one, no echo, Ctrl-S reaches the app), alternate screen, hidden cursor,
  and a panic hook that restores the terminal. `ratatui::restore` gives the
  terminal back on exit, also after an error.
- **Handing the terminal to an editor** (`external::edit`, Ctrl-E in the note
  editor): the body goes to a temporary `.md` file (mode `0600`, removed
  afterwards, except when the edited text cannot be read back, or the
  editor fails after changing the file: then it is
  kept and a popup shows its whole path); raw mode and the alternate screen are turned
  off, `$VISUAL` / `$EDITOR` / `vi` runs on the file (split into words the
  way a shell would: `code --wait` and `"/path with spaces/vim"` both work,
  other `\` are kept for Windows paths), then both are turned
  back on and `terminal.resize` clears the screen and forgets the last frame,
  so the next one is drawn whole. Not `terminal.clear()`: in this ratatui it
  asks the terminal for the cursor position and fails if no answer comes. The
  formula images are forgotten too (`formula::forget`), since the terminal
  may have dropped them, and sent again when shown. The
  final newline editors add is removed; an editor that fails or cannot run
  leaves the body as it was and says so in the key bar. The temporary file
  stays until the terminal is back: if it cannot be taken back, the app
  exits with `Error::EditKept`, which keeps the file (or, if no edit came
  back, writes the body as it was to a new one) and names it, so `main`
  prints where the note text is.
- **Input:** `read_key()` blocks for the next event and returns only key
  presses; anything else (a resize) returns `None` and the loop just draws
  again.
- **Main loop:** draw → read a key → clear the message (a message lasts one
  key) → `Ui::handle_key`, which returns an `Outcome`: `Stay`, `Open(modal)`
  (the loop opens it) or `Quit` (`q` or `Ctrl-C`; the loop ends).
- **Message line:** `Ui` holds a `ui::message::Message`, an error or
  information, and passes it to every view: `&Message` to draw it,
  `&mut Message` to the keys and modals that report something. Errors are
  bold and red; information uses the terminal's text colour and never
  replaces an error (`Message::info` does nothing then).
- **Screens:** `Ui` holds the active `Screen` (Problems, Notes) and the view
  of each one; a hidden screen keeps its state. `Ui::handle_key` first takes
  the keys every screen shares (`1` / `2` jump to a screen, `Tab` /
  `Shift-Tab` switch, `Ctrl-C` quits), then passes the rest to the active
  view. The header shows one tab per screen, labelled with its key; the
  active one in reverse video.
- **Ctrl-C** quits on any screen and cancels any popup, like Esc
  (`is_ctrl_c` / `is_cancel` in `ui/mod.rs`).
- **Quitting:** `q` quits from a screen's top level and backs out one level
  otherwise (reading a note); Esc never quits.
- **Text:** widths are measured in terminal columns, not bytes or chars
  (`text::width`, `unicode-width`); characters the Unicode tables do not know,
  such as icon fonts, count as one column. `fit` cuts a text to an exact width
  with "…"; `wrap_columns` splits it over several lines (long URLs in the
  details panel); `wrap_spans` lays styled text out at word boundaries,
  with one prefix for the first line and another for the rest.
- **Markdown** (`markdown::render(text, width)`): `pulldown-cmark` parses,
  and the module draws headings (the `#` kept, dimmed), emphasis, inline
  and block code, lists (`•`, numbers, `☐`/`☑` tasks, nested), quotes
  (`│`), links (the URL after the text), tables, rules and formulas (in
  the text for `$...$`, on lines of their own for `$$...$$`). It wraps the
  text itself, so a list item or a quote keeps its indentation on every
  line, and every line it returns is one row. A single newline breaks the
  line, unlike standard Markdown: a note shows its lines as written.
- **Formulas** (`latex.rs`): the `techxt` crate converts them, built once
  (`LazyLock`) with upright letters (its default italic ones, `𝑎`, are
  separate characters that look odd in a terminal) and unknown commands
  kept as written instead of dropped. `to_unicode` gives one line for `$...$`
  (`x^2` → `x²`, `\frac{a}{b}` → `a/b`, `x_b` when Unicode has no small
  `b`); `display_lines` gives the 2D layout of `$$...$$` (aligned rows, big
  braces for `cases`, matrices), which the Markdown renderer keeps without
  wrapping. A formula that cannot be parsed is shown as written. Two touch-ups
  afterwards: `^∘` → `°`, `'` → `′`.
- **Formulas as images** (`formula.rs`), only for `$$...$$` and only on
  terminals with a real graphics protocol (Kitty, iTerm2, Sixel; half
  blocks are not used). At startup (`formula::init`, after entering the
  alternate screen) `ratatui-image`'s `Picker` asks the terminal what it
  shows and how big a cell is, waiting at most 500 ms. Asking a terminal
  that never answers would leave the question's reader taking the next keys,
  so it only asks terminals known to answer (`TERM=xterm-kitty`, Ghostty,
  WezTerm, iTerm2, `KITTY_WINDOW_ID`), never inside tmux or Zellij;
  `UPSOLVEP_IMAGES=1` / `0` overrides the guess. Each formula is typeset
  once by RaTeX (parse, display-style layout, PNG on a transparent
  background in the colour of the Unicode formulas, its em one cell high,
  never scaled) and kept in a thread-local cache (up to 256 formulas).
  Images that cannot be made (a formula RaTeX rejects) are remembered as
  missing, and the Unicode text stays.
- **Placing the images:** `markdown::render` returns a `Rendered`: the
  lines, plus an `ImageSpot` (first row, column, block of cells) for each
  display formula that has an image and fits the width. Its rows hold the
  Unicode text, with blank rows added if the image is taller, so the text
  around it is laid out the same either way. `Rendered::draw(frame, area,
  scroll)` draws the lines and then, for each formula wholly in view, clears
  its block and draws the image over it; a formula cut by an edge shows its
  Unicode text instead of half an image. `Rendered::below` puts header lines
  (the note's title, dates, links) above and moves the spots down. On Kitty
  the image travels in the cells (Unicode placeholders), so popups and
  scrolling over it need nothing special.
- **Colours:** theme colours are xterm-256 palette indices. Platform colours
  (stored as 0xRRGGBB, read into `model::Rgb` by `db/catalog.rs`) are sent
  exactly when the terminal advertises truecolor (`COLORTERM=truecolor` or
  `24bit`), otherwise mapped to the nearest of the 256 colours.
- **Selected row:** a `▸` in the first column (`theme::CURSOR`) plus the
  `SELECTED_BG` background, in the problem and note lists, the pickers and
  the filter popup. The mark keeps the selection visible without colours (`NO_COLOR`,
  monochrome terminals); the list reserves its column on every row, so the
  other columns never shift.
- **Glyphs and widths:** marks, checkboxes and rules (`CHECKED`,
  `SOLVED_MARK`, `RULE_H`, ...) and the widths several views share
  (`ICON_COLS`, `LABEL_COLS`) live in `theme.rs`; the box padding is
  `frame::BOX_PADDING`. Views use these names, never the literals.
- **Minimum size:** 40×8 for the problems screen (`ui::MAIN_MIN_COLS` /
  `MAIN_MIN_ROWS`), 60×14 for the problem form and filter popup
  (`ui::POPUP_MIN`), 40×8 for the notes screen, 40×10 for the note editor.
  The problems screen shows its notes panel under the details from 20
  rows, also when the details take a narrow screen; below that the details
  need all the height, and `n` opens the notes in the popup directly. If
  the panel had the focus, it goes back to the list (side by side) or the
  details (narrow). Smaller terminals get a message instead of the screen; the
  problem form and filter popup clear the screen and show the same message
  (`frame::draw_too_small`). The small popups are still drawn, shrunk to the
  screen. A popup's hints that do not fit drop from the end, keeping the
  last one, the way out (`frame::fit_hints`; the filter popup below
  about 74 columns). The keys dropped there still work; that they are not
  shown is accepted.
- **Narrow terminals:** from 80 columns the notes list and the selected note
  are side by side; below that (a tmux split) they take the whole screen in
  turn. The problems screen does the same: below 80 columns it shows the
  list, and `l`/`→` shows the details (with the notes panel, if there is
  room) until Esc. `Enter` still edits, as side by side. Widened, the
  details go back beside the list. A list narrower than 46 columns inside
  its border drops the topic column (`TOPIC_LIST_COLS`) so the names keep
  their room.
- **Reading a note:** on the notes screen Enter goes into the selected note:
  j/k then scroll it instead of moving between notes, and Esc or `q` goes
  back to the list. Side by side the note's border lights up; narrow, the
  note takes the screen. It starts from the top each time, and when another
  note becomes the selected one (after a delete). The scroll is clamped
  with the size of the last frame, as in the note popup.

### Modals

Popups (confirm, prompt, pickers, problem form, new contest form, filter
popup) and the note editor are **modal**: each runs its own small loop until
it is answered. The note editor takes the whole screen instead of drawing
over a background (a note can be long).

- **Every frame a popup redraws what is underneath first**, through a
  `background` closure, then draws itself on top. Nested popups chain them:
  the topics picker redraws the main screen and the problem form below it, so
  a resize keeps every layer right.
- **Keys don't open popups directly.** `handle_key` methods return what
  should happen, and the loop that owns the terminal does it:
  - `ProblemsView::handle_key` → `Outcome<Modal>`: `Stay`, `Quit` (`q`),
    or `Open` a modal (`ConfirmDelete`, `AddProblem`, `EditProblem`, `Filter`, `ViewNote(id)`,
    `ChooseNote`, `Help`), opened by
    `ProblemsView::open`; `NotesView` likewise (`ConfirmDelete`, `NewNote`,
    `EditNote`, `Help`). `Help` takes its page from the view's focus when
    it opens. `Ui` wraps them in its own `Modal` and sends each back to
    its view.
  - The problem form, contest form, filter popup, pickers and note editor
    have their own `Step` / `Outcome` enums (`Stay`, `Close`, `Pick(...)`,
    `SaveAs`, `AskUnsaved`, ...).

  This keeps all key handling testable without a terminal.
- **Keys are defined once, in a table** (`ui/keymap.rs`), for each part of
  the problems and notes screens: the problem list, the details on a
  narrow screen, the notes panel, the note list, reading a note. A row (`Binding`) holds an action, the keys
  that trigger it, how the help shows them, a label, a help section and an
  optional key bar hint. `handle_key` looks the key up (`keymap::action`)
  and matches on the action; the match covers every action, so a new one
  does not build until it is handled. The key bar is the rows with a hint,
  in table order (`keymap::hints`); the view changes the hints that depend
  on the state (the status name on `s`, `e edit` only with a note
  selected). The help is the rows of the focused table plus the keys every
  screen shares (`help::Page`), grouped by `Section`. A test per table
  checks that each action has one row and no key is in two. Popups and
  forms still match keys directly, and have no help (their key bar shows
  their keys).
- **Borrowing:** a background closure borrows the app (and the views it
  redraws) while the popup runs. A popup that changes the app while open (the
  new contest form creates the contest) receives its background as
  `impl FnMut(&mut Frame, &App)` and passes the app in at each draw, instead of
  the closure holding a borrow for the whole loop.
- **Edited copies:** the problem form edits a clone of the problem, the
  note editor a clone of the note, the filter popup a clone of the active
  filter, and `picker::multi` returns a new set (`None` on Esc). Nothing
  changes in the app until the user saves / closes. If the filter popup
  cannot store its edits on close, it stays open with them and the error;
  Esc again (the hint says "esc discard") closes without them.
- **Unsaved changes:** the note editor and the problem form compare their
  fields with what they opened; the new contest form checks whether anything
  was typed. Esc or Ctrl-C with changes asks
  (`popup::unsaved`): `y` save, `n` discard, any other key keeps editing.
  This also gives a way to save where Ctrl-S never reaches the app (some
  multiplexers take it).

### Screens and widgets

| Module             | What it draws                                               |
|--------------------|-------------------------------------------------------------|
| `header.rs`        | App name, one tab per screen (active one reversed), a summary at the right if it fits |
| `problems_view.rs` | Header summary (filter name, status, counts), problem list (`Table` + `TableState`, which keeps the selected row visible), details of the selected problem (beside the list, or alone on a narrow screen; `t` hides the topics in both, a screen state not saved between runs), the notes panel under them (its notes, newest first; a `List` with the `▸` only while it has the focus, accent border when focused, "n focus" on the bottom border otherwise), key bar for the focused part |
| `help.rs`          | Every key for where the user is, by section (bold heading, keys in the accent colour in one column, labels dimmed); 60 columns wide or the screen's width, as high as the page up to the screen minus 2 rows; j/k scroll and "rows 1–7 of 29" when it does not fit (the position left out where it would cover the hints). Below its screen's minimum size it draws nothing |
| `note_popup.rs`    | One note, read-only, in a window of 4/5 of the screen (at most 100 columns): the same lines as the notes screen, scrolled with j/k; "rows 1–14 of 46" when it does not fit |
| `notes_view.rs`    | Header summary (note count), note list (title, local date of the last edit), the selected note (`note_lines`: title, dates, topics, problems, the body rendered from Markdown; accent border while reading it; "rows 1–15 of 46" on its bottom border when it does not fit), key bar; one pane at a time below 80 columns |
| `note_editor.rs`   | Title (one-line field), Topics and Problems (the linked names, cut to the width; Enter opens a multi picker: topics by category, every problem by name, also those the filter hides), then the body (`ratatui-textarea`: word wrap, undo / redo, Tab indents). From 120 columns a live preview (the body rendered) sits at its right and scrolls with the cursor; F2 hides it. Narrower, F2 shows the preview instead of the body (j/k scroll it). `›` and the label colour mark the focused field; "unsaved" in the header summary; key bar for the focused field |
| `problem_form.rs`  | Name, URL, Platform, Contest, Topics, Status; the new contest form on top |
| `filter_view.rs`   | Status, checkbox tree of categories / topics, saved filters (● marks the active one) |
| `picker.rs`        | Choose one / tick several; group headers cannot be chosen and are skipped by the cursor. `/` searches: only labels containing the text (ignoring case) are shown, with their group headers; ticks are kept while searching. The height follows the full list, so it does not jump while typing |
| `popup.rs`         | Yes / no; save / discard / keep editing; where an unreadable edit was kept (the whole path); one line of text |
| `frame.rs`         | Centred rounded box over a cleared area; key hints for a popup's bottom row |
| `text_input.rs`    | One-line field: edits by character, scrolls horizontally, reverse-video cursor |
| `keybar.rs`        | "key label" hints; when they don't fit, the last stays and the ones before it are left out from the right; the message on the right (errors in red) |

## Keys

| Where        | Keys |
|--------------|------|
| Any screen   | `1` problems, `2` notes, `Tab`/`Shift-Tab` switch screen, `?` help (the keys for the focused part), `Ctrl-C` quit |
| Problems     | `j/k` `↑↓` move, `g/G` `Home/End`, `PgUp/PgDn`, `a` add, `e`/`Enter` edit, `space` solved, `s` status, `f` filter, `t` hide / show topics, `d` delete, `n` the problem's notes, `q` quit; below 80 columns `l`/`→` the details |
| Details (narrow) | `j/k` `↑↓` next / previous problem, `e`/`Enter` edit, `space` solved, `n` the problem's notes, `d` delete, `t` hide / show topics, `Esc`/`q`/`h`/`←` back to the list |
| Notes panel  | `j/k` `↑↓` `g/G` `Home/End` move, `Enter`/`l`/`→` read the note, `Esc`/`n`/`q`/`h`/`←` back to the problem list (narrow: to the details) |
| Help         | `j/k` `↑↓` scroll, `PgUp/PgDn`/`space` page, `g/G` `Home/End` top / bottom, `Esc`/`q`/`?`/`Enter`/`Ctrl-C` close |
| Note popup   | `j/k` `↑↓` scroll, `PgUp/PgDn`/`space` page, `g/G` `Home/End` top / bottom, `Esc`/`q`/`Enter`/`Ctrl-C` close |
| Notes        | `j/k` `↑↓` move, `g/G` `Home/End`, `PgUp/PgDn`, `a` new, `e` edit, `d` delete, `q` quit, `Enter`/`l`/`→` read the note |
| Reading a note | `j/k` `↑↓` scroll, `PgUp/PgDn`/`space` page, `g/G` `Home/End` top / bottom, `a` new, `e` edit, `d` delete, `Esc`/`q`/`h`/`←` back to the list |
| Note editor  | Fields in order: Title, Topics, Problems, body. Title: `Enter`/`Tab`/`↓` next. Topics / Problems: `Enter` open the picker, `Tab`/`↓` next, `Shift-Tab`/`↑` previous. Body: `Shift-Tab`, or `↑` on the first line, back to Problems; `Tab` indents; the rest is `ratatui-textarea`'s editing (arrows, `Home/End`, `Ctrl-U`/`Ctrl-R` undo / redo, ...). Everywhere: `F2` show / hide the preview, `Ctrl-E` edit the body in `$EDITOR` (here Ctrl-E is not "end of line": End is), `Ctrl-S` save, `Esc`/`Ctrl-C` close (asks if unsaved). Narrow preview shown: `j/k` `↑↓` `PgUp/PgDn` `g/G` scroll it |
| Unsaved      | `y` save, `n` discard, any other key keeps editing |
| Problem form | `Tab`/`↓` next field, `Shift-Tab`/`↑` previous, `Enter` next field (text) or open picker, `h/l` `←/→` platform, `space`/`Enter` status, `Ctrl-S` save, `Esc`/`Ctrl-C` close (asks if unsaved) |
| Contest form | `Tab`/`↓`/`Enter` next field, `Shift-Tab`/`↑` previous, `Enter` on the last field or `Ctrl-S` save, `Esc`/`Ctrl-C` close (asks if something was typed) |
| Filter popup | `j/k` `↑↓` `g/G` `PgUp/PgDn` move, `Tab` `h/l` `←/→` switch column, `space` tick, `/` search the topics, `s` status, `n` save as, `Enter` activate, `x` delete, `Esc` clear the search, else close and store; `Ctrl-C`/`q`/`f` close and store (if that fails: stay open, again to discard) |
| Filter search | typing edits the search text (topics whose name contains it, under their category; a matching category shows all its topics), `↑↓` `PgUp/PgDn` move, `Enter` done (keeps the filter), `Esc` clear, `Ctrl-C` close the popup |
| Pickers      | `j/k` `↑↓` `g/G` `PgUp/PgDn` move, `Enter` choose / accept, `space` tick (multi), `/` search, `Esc` clear the search or cancel, `Ctrl-C`/`q` cancel |
| Picker search | typing edits the search text, `↑↓` `PgUp/PgDn` move, `Enter` done (keeps the filter), `Esc` clear, `Ctrl-C` cancel the picker |
| Confirm      | `y` yes, any other key cancels |
| Text prompt  | `Enter` accept, `Esc`/`Ctrl-C` cancel |
| Text fields  | `←/→`, `Home/End` or `Ctrl-A/Ctrl-E`, `Backspace` (`Ctrl-H`), `Delete`, `Ctrl-U` clear |

Outside text fields, other keys with `Ctrl` or `Alt` are ignored (so `Ctrl-Q`
does not quit).

## Dependencies

| Crate           | Used for                                                      |
|-----------------|---------------------------------------------------------------|
| `rusqlite`      | SQLite; the `bundled` feature compiles SQLite into the binary, so the system's version does not matter |
| `ratatui`       | Widgets, layout and rendering; its `crossterm` backend handles the terminal and keys (`ratatui::crossterm`) |
| `dirs`          | The user's data directory on each system                       |
| `unicode-width` | Column width of characters                                     |
| `jiff`          | `Timestamp` for note times (also in `model`), shown as local dates and times (time zone from the system) |
| `ratatui-textarea` | Multi-line text editing for the note body (same ratatui and crossterm versions) |
| `pulldown-cmark` | Markdown parser (CommonMark plus tables, tasks, strikethrough and `$` math); without its default features, which build HTML |
| `techxt`        | LaTeX formulas to Unicode text, inline and in 2D (display) |
| `ratex-parser`, `ratex-layout`, `ratex-render`, `ratex-types` | Typesetting `$$` formulas as PNG images (KaTeX's layout in Rust); `embed-fonts` puts the math fonts in the binary |
| `ratatui-image` | Asking the terminal what images it shows and drawing them in cells (Kitty, iTerm2, Sixel); only its `crossterm` feature |
| `image`         | Decoding RaTeX's PNG for `ratatui-image`; only the `png` feature |
| `thiserror`     | Derives `Display`, `source()` and `From` for the crate's `Error` |
