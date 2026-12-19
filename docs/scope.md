# upsolvep — Project Scope

## The idea

A terminal application (TUI) to keep a personal log of competitive programming
problems (Codeforces, AtCoder, CSES, etc.). It is used to save problems,
classify them by topic, track which ones are solved, and quickly find what to
practice next.

The long-term goal is a study tool: besides listing problems, it will allow
taking notes per topic, linking them to specific problems, and generating
random practice sets.

## Tools

| Component | Choice                | Notes                                                  |
|-----------|-----------------------|--------------------------------------------------------|
| Language  | Rust (edition 2024)   |                                                        |
| Interface | ratatui + crossterm   | Terminal UI; Unicode, 256 colours and truecolor        |
| Database  | SQLite via rusqlite   | Single local file, no server; SQLite is compiled into the binary (`bundled`) |
| Build     | Cargo                 | `cargo run`, `cargo test`, `cargo install --path .`    |

## MVP

**Status: done.**

1. **Add** a new problem.
2. **Edit** an existing problem.
3. **Delete** a problem.
4. **Assign topics** to a problem (a problem can have several topics: a
   many-to-many relationship).
5. **Mark as solved / unsolved.**
6. **Filter** the problem list by topic and/or status.

### Also implemented

- **Contests:** a problem can name the contest it comes from; new contests are
  created from the problem form.
- **Categories:** topics are grouped into categories; filtering by a category
  selects all its topics (checkbox tree in the filter popup, searched with
  `/`).
- **Saved filters:** the current filter can be saved under a name, activated
  later and deleted. The default filter is restored on startup.
- **Platform colours and category icons** in the problem list.
- **Hidden topics:** `t` hides the topics in the problem list and the
  details, so they do not give away the solution; not saved between runs.
- **Separate development data:** debug builds use their own database, so
  development never touches the real one.
- **Notes:** notes with a title and a Markdown text, on their
  own screen, written in a full-screen editor and linked by hand to topics
  and problems. A problem's notes are listed under its details and open in a
  floating window to read. They are independent: deleting a linked problem or
  topic only removes the link. The Markdown is shown rendered, with a live
  preview in the editor, and the text can be edited in the user's own
  editor (`$EDITOR`). Formulas are shown in Unicode (`aᵢ ≤ 10⁹`); on
  terminals that show images (Kitty, Ghostty, WezTerm, iTerm2), `$$`
  formulas are typeset as images.
- **Help:** `?` on the problems and notes screens lists every key of the
  part that has the focus (the list, the notes panel, a note being read),
  including the ones the key bar has no room for (`t` hide topics). The
  keys are defined once, so the help and the key bar follow them. Forms,
  the note editor, the filter popup and the pickers have only their key
  bar for now.

## Future work

- **Inline formulas as images:** only `$$` formulas become images; `$...$`
  in the text stays Unicode (an image would not flow with the words).
- **Random practice sets:** a list of N random problems chosen with filters
  (topics, solved or unsolved, difficulty, ...).
- **Schema migrations:** numbered changes to existing databases
  (`PRAGMA user_version`), needed before the first change to a table; with a
  backup of the file before migrating.
- **Publishing:** README, licence, installation with `cargo install`.
- Other ideas as they come up.

The design (especially the database schema) should leave room for these
features without a rewrite.

## Decisions

- [x] **Problem fields:** name, URL, platform, contest (optional), solved,
      topics (see [schema.puml](schema.puml)).
- [x] **Who creates what:** platforms, categories and topics are predefined
      (seeded, not editable from the app). Problems, contests and saved
      filters are created by the user.
- [x] **Statuses:** only solved / unsolved.
- [x] **Data location:** one SQLite file in the user's data directory
      (`~/.local/share/upsolvep/` on Linux).
