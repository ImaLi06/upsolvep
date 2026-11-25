# Pending work

A hand-off note between work sessions: what is in progress, what comes
next, and how to work on this repo. Delete it (or move what is left to
`docs/scope.md`) once it is empty.

## State (2026-11-24)

- The Notes feature (steps N1–N8) is done: notes screen, editor with live
  preview, links to topics and problems, notes panel and popup on the
  problems screen, Markdown, LaTeX in Unicode, `$EDITOR` with Ctrl-E, and
  `$$` formulas as images on Kitty-like terminals.
- The refactor to follow `CLAUDE.md` (R0–R6) is done and committed; its plan
  file is gone. What it left open is items 5 and 6 below.

## Next

From an earlier review of the app. None is started; pick one at a time.

### 1. Problem form: Esc asks before losing changes

Now Esc (or Ctrl-C) in the problem form cancels at once, and only Ctrl-S
saves (`src/ui/views/problem_form.rs`). Ctrl-S never reaches the app in some
terminals and multiplexers, and Esc throws the changes away.

Proposal: do as the note editor does. If the form has changes, Esc asks with
`popup::unsaved`: `y` save, `n` discard, any other key keeps editing. Without
changes, Esc closes as now. The contest form could get the same.

### 2. `?` help screen

There is no help inside the app; the key bar only shows the keys that fit.

Proposal: `?` opens a popup with the keys of the screen it was pressed on,
the same lists as the Keys table in `docs/architecture.md`, scrollable like
the note popup. `? help` in the key bar of each screen. Open questions: one
popup per screen or one for everything; whether it also works inside the
forms and the editor (not in text fields, where `?` is typed).

### 3. Problems screen below 80 columns

Now the problems screen needs 80×14; narrower (a tmux split, half a screen)
it only shows `Terminal too small (min 80x14)`. The notes screen already
handles this with one pane at a time.

Proposal:

- **Wide (≥ 80 columns):** as now, the list and the details side by side.
- **Narrow:** only the list, dropping the least important columns first
  (topics). `l` / `→` shows the details and the problem's notes on the whole
  screen; `Esc` / `h` / `←` / `q` goes back to the list.
- Open decision: in the narrow layout, does `Enter` keep editing the problem
  (the current behaviour, so the details are only reached with `l` / `→`), or
  open the details like on the notes screen (then `e` edits)? The proposal
  was to keep `Enter` = edit, since on this screen editing is more common
  than reading.
- Find the new minimum width (the notes screen uses 40×8).

### 4. Filter popup: `/` search

The topic tree and the saved filters in the filter popup cannot be
searched; every other list that pops up searches with `/` (UI
Conventions). Proposal: as in the picker, `/` filters the topics by name,
keeping their category rows and the ticks; `Esc` clears the search before
closing.

### 5. Deleting the active filter when the default cannot load

`delete_saved_filter` loads the default filter first and deletes nothing if
it cannot. The message then says "Cannot delete the filter: database error:
...", though the delete was never tried. A new `Error` variant saying the
default filter could not be loaded would be clearer. A new variant changes
`src/error.rs`: ask first.

### 6. Test: a failed list reload after creating a problem

`save_problem` only says the filter hides the new problem when the list
reloaded (`listed.is_ok()` in `src/app/problems.rs`). No test fails if
that check is removed. The refactor chose not to test it, since the write
and the reload use the same tables. One way it can still be tested: save
one problem (this caches its insert), `DROP TABLE problem_topic`, then
create a problem with no topics. The create works, the reload fails:
`hidden` must be false and `stale` an error. Decide whether to add it.

### Later

- Inline `$...$` formulas as images (now only `$$` ones are).
- The rest of `docs/scope.md` → Future work (random practice sets, schema
  migrations, publishing).

## How to work on this repo

- Code, docs, comments, commit messages and the database are in English;
  the conversation is in Spanish.
- One step at a time: explain the step, write it, run `cargo fmt`,
  `cargo clippy --all-targets -- -D warnings` and `cargo test`.
- Suggest the commit; commit only when asked.
- Files may change between steps (the user edits too): read them again
  before editing.
- No changes to finished files that were not asked for: explain and ask
  first.
- Before writing a parser or converter by hand, look on crates.io for one
  and compare.
- Debug builds (`cargo run`) use `~/.local/share/upsolvep-dev/`, never the
  real data in `~/.local/share/upsolvep/`.
- `docs/testing.md` explains the tests and how to drive the app in a
  pseudo-terminal with `script`. From Kitty, set `UPSOLVEP_IMAGES=0` for
  such runs.
- If `cargo` is not found in a non-interactive shell:
  `export PATH="$HOME/.cargo/bin:$PATH"`.
