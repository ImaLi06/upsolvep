# Known bugs

Found during the refactor (`REFACTOR.md`). Each bug gets fixed in its own
step, starting with a test that fails.

## B1. A failed reload after saving a problem is hidden

- **Where:** `src/app/problems.rs`, `App::save_problem`.
- **What happens:** a new problem is created, then `reload` fails and sets
  "Cannot load problems: ...". The old list does not contain the new problem,
  so `save_problem` thinks the filter hides it and replaces the error with
  the info message "Saved, but the active filter hides it".
- **Why it matters:** `CLAUDE.md` says never to replace an error with an
  info message, and never to hide a failed reload. The user thinks the list
  is up to date when it is not.
- **Only on create:** when an existing problem is edited, the old list still
  holds its id, so the error stays on screen.
- **Reproduce (test):** save one problem, drop `problem_topic`, then save a
  new problem with no topics. The create still works (its insert statement
  is already cached and never runs), the load fails, and the message is
  "Saved, but the active filter hides it".
- **Fix (R4):** `reload` returns its error. `save_problem` reports it and
  only checks "hidden" when the reload worked (`Saved { hidden: bool }`).
- **Similar:** `delete_selected` calls `reload` then `reload_notes`. If both
  fail, the notes error replaces the problems error. Check it in R4.
