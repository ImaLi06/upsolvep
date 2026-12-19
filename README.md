# upsolvep

A terminal app to keep a personal log of competitive programming problems:
save the problems you meet on Codeforces, AtCoder, CSES and other judges, tag
them by topic, mark them solved, and filter the list to decide what to
practice next.

```
  ◆ upsolvep    1 Problems  2 Notes                             Default · all · 6 shown · 4 solved
╭─ Problems ───────────────────────────────────────────────╮╭─ Details ────────────────────────────╮
│  ○ Counting Rooms         CSES           DFS           +1││                                      │
│  ✓ Dijkstra?              Codeforces     Dijkstra        ││  Static Range Minimum Queries        │
│  ✓ Frog 1                 AtCoder        Basic DP        ││  https://cses.fi/problemset/task/16  │
│  ○ Knapsack 1             AtCoder        Knapsack        ││  47                                  │
│▸ ✓ Static Range Minimum … CSES           Sparse table  +1││                                      │
│  ✓ Watermelon             Codeforces   * Greedy          ││  Platform  CSES                      │
│                                                          ││  Contest   —                         │
│                                                          ││  Status    ✓ solved                  │
│                                                          ││                                      │
│                                                          ││  Topics                              │
│                                                          ││       Sparse table  Data Structures  │
│                                                          ││       Segment tree  Data Structures  │
╰──────────────────────────────────────────────────────────╯╰──────────────────────────────────────╯
  a add   e edit   space solved   s all   f filter   d delete   q quit
```

## Features

- **Problems** with name, URL, platform, contest (optional), topics and
  solved / unsolved status. Add, edit, delete.
- **A predefined catalog**: more than 25 judges with their colours, and
  around 70 techniques (segment tree, Dijkstra, digit DP, ...) grouped in
  categories (Graph Theory, Data Structures, ...).
- **Contests**: say where a problem comes from (ICPC World Finals 2019, ...);
  new contests are created from the problem form.
- **Filters** by status and by topic: tick whole categories or single topics
  in a checkbox tree. The default filter keeps its state between runs, and
  you can **save** filters under a name and switch between them.
- **Hide topics**: `t` hides the topics in the problem list and the
  details, so they do not tell you how to solve a problem. They show again
  when the app starts.
- **Notes**: write notes in Markdown on their own screen (a title and a
  text) and link them to topics and problems. A problem's notes are listed
  under its details, and each opens in a floating window to read. Notes stay
  when the problems or topics they link to are deleted. The Markdown is
  shown rendered (headings, lists, code, quotes, tables...), with a live
  preview while you write. LaTeX formulas (`$a_i \le 10^9$`) are shown in
  Unicode (`aᵢ ≤ 10⁹`), fractions, roots, cases and matrices included; on
  terminals that show images (Kitty, Ghostty, WezTerm, iTerm2), formulas on
  their own lines (`$$...$$`) are shown typeset, as images.
- **Everything in one local file** (SQLite), no account, no server.

## Requirements

- A terminal of at least **40×8**; the problem form and the filter need
  **60×14**. Below 80 columns the screens show one pane at a time.
- Optional: a [Nerd Font](https://www.nerdfonts.com/) for the category icons.
  Without it the icons show as blanks or boxes; everything else works.
- To build: **Rust** (install it with [rustup](https://rustup.rs/)) and a C
  compiler, used to compile the SQLite bundled in the program
  (`build-essential` on Debian / Ubuntu, Xcode command line tools on macOS).

Developed and tested on Linux. macOS and Windows should work, but have not been
tried.

## Install

From a clone of this repository:

```sh
cargo install --path .
```

This builds an optimized binary and puts it in `~/.cargo/bin/` (already in
your `PATH` if Rust was installed with rustup). Then, from any directory:

```sh
upsolvep
```

To update, pull the new version and run `cargo install --path .` again. To
remove it, `cargo uninstall upsolvep` (your data is kept).

## Usage

| Where        | Keys |
|--------------|------|
| Anywhere     | `1` problems, `2` notes, `Tab` switch screen, `?` all the keys for where you are, `Ctrl-C` quit |
| Main screen  | `j/k` or `↑↓` move, `g/G` first / last, `a` add, `e` or `Enter` edit, `space` solved / unsolved, `s` show all / unsolved / solved, `f` filter, `t` hide / show topics, `d` delete, `n` notes of the problem (`j/k` choose, `Enter` read, `Esc` back), `q` quit. Below 80 columns only the list is shown: `l` or `→` shows the details (`j/k` next / previous problem, `e` or `Enter` edit, `space` solved, `n` notes, `d` delete, `t` hide / show topics, `Esc`, `q`, `h` or `←` back to the list; `q` does not quit there) |
| Notes        | `j/k` or `↑↓` move, `a` new, `e` edit, `d` delete, `q` quit; `Enter` goes into the note to read it (`j/k` scroll, `Esc` back) |
| Note editor  | `Tab` / `Shift-Tab` move between title, topics, problems and text, `Enter` on Topics or Problems opens a list to tick them, `F2` show / hide the preview, `Ctrl-E` edit the text in your `$EDITOR`, `Ctrl-S` save, `Esc` close (asks first if there are unsaved changes) |
| Problem form | `Tab` / `Shift-Tab` move between fields, `Enter` open a list (platform, contest, topics), `←/→` change platform, `space` solved, `Ctrl-S` save, `Esc` close (asks first if there are unsaved changes; the new contest form too, when something was typed) |
| Filter popup | `space` tick a category or topic, `/` search the topics (a category's name shows all its topics), `s` status, `Tab` saved filters, `Enter` activate, `n` save as, `x` delete, `Esc` clear the search or close (if the changes cannot be saved, it stays open: `Esc` again discards them) |

In every list that pops up (platforms, contests, topics, problems, the
filter popup's topics), `/` searches by name. In every popup, `Ctrl-C` works like `Esc`.

The full list is in [docs/architecture.md](docs/architecture.md#keys).

Formula images: the app asks the terminal at startup whether it shows
images, but only terminals known to answer (asking one that does not would
lose your first keys), and never inside tmux or Zellij. To decide yourself,
set `UPSOLVEP_IMAGES=1` (always ask) or `UPSOLVEP_IMAGES=0` (never: Unicode
only).

## Your data

Everything is stored in one SQLite file:

| System  | File |
|---------|------|
| Linux   | `~/.local/share/upsolvep/problems.db` (or `$XDG_DATA_HOME/upsolvep/`) |
| macOS   | `~/Library/Application Support/upsolvep/problems.db` |
| Windows | `%APPDATA%\upsolvep\problems.db` |

It is created on the first run. To back it up, copy the file; with the
`sqlite3` tool you can also do it while the app is open:

```sh
sqlite3 ~/.local/share/upsolvep/problems.db ".backup problems-backup.db"
```

## Development

```sh
cargo run                      # debug build, uses its own database (upsolvep-dev/)
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt
```

Debug builds never touch the installed app's data: they use
`upsolvep-dev/` next to `upsolvep/`.

- [docs/architecture.md](docs/architecture.md): layers, modules, data, UI
  model, keys.
- [docs/testing.md](docs/testing.md): how the code is tested and how to test
  by hand.
- [docs/scope.md](docs/scope.md): what is done and what comes next.
- [docs/schema.puml](docs/schema.puml): the database schema (PlantUML).
