# Pending work

A hand-off note between work sessions: what is in progress, what comes
next, and how to work on this repo. Delete it (or move what is left to
`docs/scope.md`) once it is empty.

## State (2026-11-19)

- The Notes feature (steps N1–N8) is done: notes screen, editor with live
  preview, links to topics and problems, notes panel and popup on the
  problems screen, Markdown, LaTeX in Unicode, `$EDITOR` with Ctrl-E, and
  `$$` formulas as images on Kitty-like terminals.
- The notes screen also lets you read a note and scroll it: `Enter` goes in,
  `j/k` scroll, `Esc` back, `e` edits.
- **Not committed yet:** the formula images, the note scrolling and their
  docs (`git status`). Suggested commit:

  ```sh
  git add Cargo.toml Cargo.lock README.md docs/ src/ui/
  git commit -m "Show display formulas as images and scroll notes on the notes screen"
  ```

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

### Later

- Inline `$...$` formulas as images (now only `$$` ones are).
- The rest of `docs/scope.md` → Future work (random practice sets, schema
  migrations, publishing).

## How to work on this repo

- Code, docs, comments, commit messages and the database are in English;
  the conversation is in Spanish.
- One step at a time: explain the step, write it, run `cargo fmt`,
  `cargo clippy --all-targets` and `cargo test`.
- During the refactor (`REFACTOR.md`), commit each step once the checks and
  the reviewer pass, without asking. Otherwise suggest the commit.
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
