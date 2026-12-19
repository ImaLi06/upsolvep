//! Editing a text in the user's own editor (`$VISUAL`, `$EDITOR`).
//!
//! The text goes to a temporary file that only the user can read; the
//! terminal is handed to the editor (raw mode and the alternate screen off)
//! and taken back when it exits, then the whole screen is redrawn.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use ratatui::DefaultTerminal;
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::layout::Rect;

use crate::error::{Error, Result};
use crate::ui::render::formula;

/// Why an edit did not come back.
#[derive(Debug, PartialEq, Eq)]
pub enum Failure {
    /// The editor could not run or failed, and the text did not change. A
    /// short message for the key bar.
    Message(String),
    /// The editor saved, but the edit cannot be used: the file cannot be
    /// read back as text, or the editor failed after saving it. It is kept
    /// at `path`, so what the user typed is not lost; `reason` says why.
    Kept { path: PathBuf, reason: String },
}

/// Edit `text` in the user's editor. `Ok(Ok(text))`: the edited text;
/// `Ok(Err(failure))`: no text came back (see `Failure`). `Err` only if the
/// terminal could not be handed over or taken back.
///
/// # Errors
///
/// `EditKept` if the terminal cannot be taken back: the edit, or the text
/// as it was if no edit came back, stays in a file. `Io` if the terminal
/// cannot be handed over, or no file can be written to keep the text in.
pub fn edit(
    terminal: &mut DefaultTerminal,
    text: &str,
) -> Result<std::result::Result<String, Failure>> {
    let visual = std::env::var("VISUAL").ok();
    let editor = std::env::var("EDITOR").ok();
    let command = editor_command(visual, editor);

    // Hand the terminal over: the editor needs it as a normal one. If a
    // change fails, the ones before it are undone, so `main` gives back a
    // terminal in a known state.
    run_all(vec![
        Change {
            apply: Box::new(disable_raw_mode),
            undo: Box::new(enable_raw_mode),
        },
        Change {
            apply: Box::new(|| execute!(io::stdout(), LeaveAlternateScreen)),
            undo: Box::new(|| execute!(io::stdout(), EnterAlternateScreen)),
        },
        Change {
            apply: Box::new(|| terminal.show_cursor()),
            // Never runs: nothing comes after this change to fail.
            undo: Box::new(|| Ok(())),
        },
    ])?;

    // The edit's file stays until the terminal is back, in case it is not.
    let result = edit_file(&command, text);
    let taken_back = take_back(terminal);
    finish(text, result, taken_back)
}

/// Take the terminal back from the editor. The editor drew over
/// everything: clear the screen and forget the last frame, so the next one
/// is drawn whole. (Not `terminal.clear()`: it asks the terminal where the
/// cursor is, and fails if no answer comes in time.)
fn take_back(terminal: &mut DefaultTerminal) -> io::Result<()> {
    enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen)?;
    terminal.hide_cursor()?;
    let size = terminal.size()?;
    terminal.resize(Rect::new(0, 0, size.width, size.height))?;
    // The images sent before may be gone: send them again when shown.
    formula::forget();
    Ok(())
}

/// What `edit` of `text` returns, once `taken_back` says whether the
/// terminal is back. If it is not, the app exits and the unsaved body would
/// be lost, so it is kept in a file and the error names it.
fn finish(
    text: &str,
    result: std::result::Result<Edited, Failure>,
    taken_back: io::Result<()>,
) -> Result<std::result::Result<String, Failure>> {
    let Err(source) = taken_back else {
        // Back: the file is removed as `Edited` is dropped.
        return Ok(result.map(|edited| edited.text));
    };
    let path = match result {
        Ok(edited) => edited.file.keep(),
        // Its reason is left out: the exit message stays one line, and the
        // file itself shows what the editor left.
        Err(Failure::Kept { path, .. }) => path,
        // No edit came back, but the body may hold unsaved changes: keep
        // it as it was before the editor.
        Err(Failure::Message(_)) => match TempFile::with_text(text) {
            Ok(temp) => temp.keep(),
            // Fallback: no file to keep it in; the terminal error still says
            // why the app stopped.
            Err(_) => return Err(Error::Io(source)),
        },
    };
    Err(Error::EditKept { path, source })
}

/// A terminal operation, run at most once.
type Action<'a> = Box<dyn FnOnce() -> io::Result<()> + 'a>;

/// One change to the terminal, and how to undo it.
struct Change<'a> {
    apply: Action<'a>,
    undo: Action<'a>,
}

/// Apply `changes` in order. If one fails, undo the ones already applied,
/// last first, and return its error.
fn run_all(changes: Vec<Change<'_>>) -> io::Result<()> {
    let mut undos: Vec<Action<'_>> = Vec::new();
    for Change { apply, undo } in changes {
        if let Err(e) = apply() {
            for undo in undos.into_iter().rev() {
                // Best effort: the first error is the one to report, and
                // `main` restores the terminal again on its way out.
                let _: io::Result<()> = undo();
            }
            return Err(e);
        }
        undos.push(undo);
    }
    Ok(())
}

/// The editor to run, with its arguments ("code --wait"): `$VISUAL`, else
/// `$EDITOR`, else vi (Notepad on Windows). Empty values are skipped.
fn editor_command(visual: Option<String>, editor: Option<String>) -> Vec<String> {
    let fallback = if cfg!(windows) { "notepad" } else { "vi" };
    let command = [visual, editor]
        .into_iter()
        .flatten()
        .find(|v| !v.trim().is_empty())
        .unwrap_or_else(|| fallback.to_string());
    split_words(&command)
}

/// Split `command` into words the way a shell would, so a quoted path with
/// spaces stays one word: `'...'` keeps everything as written, `"..."` allows
/// `\"`, and outside quotes `\` escapes a space or a quote.
///
/// Any other `\` is kept, `\\` included, so Windows paths (`C:\Tools\vim.exe`)
/// work as written. This is where it differs from a shell: a quoted path
/// cannot end in `\` (`"C:\Tools\"`), which an editor path never does.
/// An unclosed quote runs to the end instead of failing: the editor
/// then reports the wrong path, which says more than a parse error would.
fn split_words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    // Separate from `word.is_empty()`: `""` is an empty word, not no word.
    let mut in_word = false;
    let mut chars = command.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut word));
                    in_word = false;
                }
            }
            '\'' => {
                in_word = true;
                word.extend(chars.by_ref().take_while(|&c| c != '\''));
            }
            '"' => {
                in_word = true;
                while let Some(c) = chars.next() {
                    match c {
                        '"' => break,
                        '\\' => word.push(chars.next_if_eq(&'"').unwrap_or('\\')),
                        c => word.push(c),
                    }
                }
            }
            '\\' => {
                in_word = true;
                let escaped = chars.next_if(|&n| n.is_whitespace() || n == '"' || n == '\'');
                word.push(escaped.unwrap_or('\\'));
            }
            c => {
                in_word = true;
                word.push(c);
            }
        }
    }
    if in_word {
        words.push(word);
    }
    words
}

/// The text the editor saved, and the file it is in: removed when this is
/// dropped, unless the file is kept.
#[derive(Debug)]
struct Edited {
    text: String,
    file: TempFile,
}

/// Write `text` to a temporary file, run `command` on it and read it back.
fn edit_file(command: &[String], text: &str) -> std::result::Result<Edited, Failure> {
    let (program, args) = command
        .split_first()
        .ok_or_else(|| Failure::Message("No editor: set $EDITOR".to_string()))?;
    let temp = TempFile::with_text(text)
        .map_err(|e| Failure::Message(format!("Cannot write a temporary file: {e}")))?;

    let status = Command::new(program)
        .args(args)
        .arg(&temp.path)
        .status()
        .map_err(|e| Failure::Message(format!("Cannot run {program}: {e}")))?;
    if !status.success() {
        // Short: it shares the key bar with the hints.
        let failed = format!("{program} failed: {status}");
        return Err(match fs::read_to_string(&temp.path) {
            // Compared without the final newline: an editor may save it
            // differently (`noeol`, `\r\n`) though nothing was typed.
            Ok(edited) if without_final_newline(&edited) == text => Failure::Message(failed),
            Err(_) if !temp.path.exists() => Failure::Message(failed),
            // Saved before failing (vim's `:w` then `:cq`, a wrapper script
            // that fails), or unreadable: it may hold what the user typed.
            _ => Failure::Kept {
                path: temp.keep(),
                reason: failed,
            },
        });
    }
    let edited = match fs::read_to_string(&temp.path) {
        Ok(edited) => edited,
        // Gone (the editor moved or removed it): nothing to keep.
        Err(e) if !temp.path.exists() => {
            return Err(Failure::Message(format!(
                "Cannot read the edited note: {e}"
            )));
        }
        // The file holds what the user typed: keep it and say where it is.
        Err(e) => {
            return Err(Failure::Kept {
                path: temp.keep(),
                reason: e.to_string(),
            });
        }
    };
    Ok(Edited {
        // Remove the final newline added above (or by the editor).
        text: without_final_newline(&edited).to_string(),
        file: temp,
    })
}

/// `text` without one final `\r\n` or `\n`, if it ends in one.
fn without_final_newline(text: &str) -> &str {
    text.strip_suffix("\r\n")
        .or_else(|| text.strip_suffix('\n'))
        .unwrap_or(text)
}

/// A temporary file, removed when this is dropped unless it is kept.
#[derive(Debug)]
struct TempFile {
    path: PathBuf,
}

impl TempFile {
    /// A new, empty `.md` file (so the editor highlights Markdown), readable
    /// only by the user on Unix.
    fn create() -> io::Result<(TempFile, File)> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.subsec_nanos());
        for attempt in 0..100 {
            let name = format!("upsolvep-note-{}-{nanos}-{attempt}.md", std::process::id());
            let path = std::env::temp_dir().join(name);
            let mut options = OpenOptions::new();
            options.write(true).create_new(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            match options.open(&path) {
                Ok(file) => return Ok((TempFile { path }, file)),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            }
        }
        Err(io::Error::other("no free temporary file name"))
    }

    /// A new temporary file holding `text`, ending with a newline as
    /// editors save text files.
    fn with_text(text: &str) -> io::Result<TempFile> {
        let (temp, mut file) = TempFile::create()?;
        file.write_all(format!("{text}\n").as_bytes())?;
        file.sync_all()?;
        Ok(temp)
    }

    /// Leave the file in place and return its path, so it survives the drop.
    fn keep(mut self) -> PathBuf {
        let path = std::mem::take(&mut self.path);
        // Skips `Drop`, which would remove the file; nothing else to free.
        std::mem::forget(self);
        path
    }
}

impl Drop for TempFile {
    fn drop(&mut self) {
        // Drop cannot return an error, and a leftover file in the temp
        // directory is harmless (private on Unix, 0600), so a failed remove
        // is ignored.
        let _ = fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn some(s: &str) -> Option<String> {
        Some(s.to_string())
    }

    /// Which part of a test change fails.
    #[derive(Clone, Copy, PartialEq)]
    enum Fails {
        Nothing,
        Apply,
        Undo,
    }

    /// A change that logs `name` when applied and `undo <name>` when undone,
    /// and fails where `fails` says.
    fn logged<'a>(
        log: &'a std::cell::RefCell<Vec<String>>,
        name: &'static str,
        fails: Fails,
    ) -> Change<'a> {
        let outcome = move |part| {
            if fails == part {
                Err(io::Error::other(name))
            } else {
                Ok(())
            }
        };
        Change {
            apply: Box::new(move || {
                log.borrow_mut().push(name.to_string());
                outcome(Fails::Apply)
            }),
            undo: Box::new(move || {
                log.borrow_mut().push(format!("undo {name}"));
                outcome(Fails::Undo)
            }),
        }
    }

    #[test]
    fn failed_change_undoes_the_ones_before_it() {
        let log = std::cell::RefCell::new(Vec::new());
        let err = run_all(vec![
            logged(&log, "raw", Fails::Nothing),
            logged(&log, "screen", Fails::Nothing),
            logged(&log, "cursor", Fails::Apply),
            logged(&log, "never", Fails::Nothing),
        ])
        .unwrap_err();
        assert_eq!(err.to_string(), "cursor");
        assert_eq!(
            *log.borrow(),
            ["raw", "screen", "cursor", "undo screen", "undo raw"]
        );
    }

    #[test]
    fn changes_that_all_work_undo_nothing() {
        let log = std::cell::RefCell::new(Vec::new());
        run_all(vec![
            logged(&log, "raw", Fails::Nothing),
            logged(&log, "screen", Fails::Nothing),
        ])
        .unwrap();
        assert_eq!(*log.borrow(), ["raw", "screen"]);
    }

    #[test]
    fn first_change_failing_undoes_nothing() {
        let log = std::cell::RefCell::new(Vec::new());
        run_all(vec![
            logged(&log, "raw", Fails::Apply),
            logged(&log, "screen", Fails::Nothing),
        ])
        .unwrap_err();
        assert_eq!(*log.borrow(), ["raw"]);
    }

    #[test]
    fn failed_undo_keeps_undoing_and_reports_the_first_error() {
        let log = std::cell::RefCell::new(Vec::new());
        let err = run_all(vec![
            logged(&log, "raw", Fails::Nothing),
            logged(&log, "screen", Fails::Undo),
            logged(&log, "cursor", Fails::Apply),
        ])
        .unwrap_err();
        assert_eq!(err.to_string(), "cursor");
        assert_eq!(
            *log.borrow(),
            ["raw", "screen", "cursor", "undo screen", "undo raw"]
        );
    }

    #[test]
    fn which_editor() {
        assert_eq!(editor_command(some("nvim"), some("vi")), ["nvim"]);
        assert_eq!(
            editor_command(None, some("code --wait")),
            ["code", "--wait"]
        );
        assert_eq!(
            editor_command(some(" "), some("nano")),
            ["nano"],
            "empty skipped"
        );
        let fallback = if cfg!(windows) { "notepad" } else { "vi" };
        assert_eq!(editor_command(None, None), [fallback]);
    }

    #[test]
    fn quoted_editor_path_stays_one_word() {
        assert_eq!(
            editor_command(None, some(r#""/opt/my editors/vim" -n"#)),
            ["/opt/my editors/vim", "-n"]
        );
        assert_eq!(
            editor_command(None, some("'/opt/my editors/vim' -n")),
            ["/opt/my editors/vim", "-n"]
        );
        assert_eq!(
            editor_command(None, some(r"/opt/my\ editors/vim")),
            ["/opt/my editors/vim"]
        );
    }

    #[test]
    fn split_words_follows_shell_quoting() {
        assert_eq!(split_words("  a   b  "), ["a", "b"], "extra spaces");
        assert_eq!(split_words(r#"a"b c"d"#), ["ab cd"], "quotes inside a word");
        assert_eq!(
            split_words(r#"a "" b"#),
            ["a", "", "b"],
            "empty quoted word"
        );
        assert_eq!(split_words(r#""say \"hi\"""#), [r#"say "hi""#]);
        assert_eq!(split_words(r"'a\ b'"), [r"a\ b"], "single quotes literal");
        assert_eq!(split_words(r"\'x\'"), ["'x'"]);
        assert_eq!(split_words("'open ended"), ["open ended"], "unclosed quote");
        assert_eq!(split_words(r#""open ended"#), ["open ended"]);
        assert_eq!(split_words(r#"\"x\""#), [r#""x""#]);
        assert_eq!(split_words(r"vim\"), [r"vim\"], "backslash at the end");
        assert_eq!(split_words(r"a\\ b"), [r"a\ b"], r"\\ is not an escape");
        assert_eq!(split_words("a\tb\nc"), ["a", "b", "c"], "any whitespace");
        assert!(split_words("").is_empty());
    }

    #[test]
    fn windows_paths_keep_their_backslashes() {
        assert_eq!(
            split_words(r"C:\Tools\vim.exe -n"),
            [r"C:\Tools\vim.exe", "-n"]
        );
        assert_eq!(
            split_words(r#""C:\Program Files\Vim\vim.exe""#),
            [r"C:\Program Files\Vim\vim.exe"]
        );
    }

    /// A shell command as an editor: `script` runs with the file as `$0`.
    #[cfg(unix)]
    fn sh(script: &str) -> Vec<String> {
        vec!["sh".into(), "-c".into(), script.into()]
    }

    #[cfg(unix)]
    #[test]
    fn edited_text_comes_back() {
        // Saved without changes: exactly the same text.
        assert_eq!(edit_file(&sh("true"), "a\n\nb").unwrap().text, "a\n\nb");
        // A line added, the way an editor saves it (with a final newline).
        assert_eq!(
            edit_file(&sh(r#"echo more >> "$0""#), "a").unwrap().text,
            "a\nmore"
        );
        // Replaced, without a final newline.
        assert_eq!(
            edit_file(&sh(r#"printf new > "$0""#), "old").unwrap().text,
            "new"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_private_and_removed() {
        // The "editor" writes the file's path and permissions into it.
        let script = r#"printf '%s %s' "$0" "$(ls -l "$0" | cut -c1-10)" > "$0""#;
        let edited = edit_file(&sh(script), "secret").unwrap();
        let (path, mode) = edited.text.split_once(' ').unwrap();
        let path = PathBuf::from(path);
        assert!(path.extension().is_some_and(|e| e == "md"));
        assert_eq!(mode, "-rw-------");
        assert!(path.exists(), "there until the terminal is back");
        drop(edited);
        assert!(!path.exists(), "removed afterwards");
    }

    /// A finished edit, the way `edit_file` returns it.
    fn edited(text: &str) -> Edited {
        let (file, mut handle) = TempFile::create().unwrap();
        handle.write_all(text.as_bytes()).unwrap();
        Edited {
            text: text.to_string(),
            file,
        }
    }

    fn lost_terminal() -> io::Result<()> {
        Err(io::Error::other("no tty"))
    }

    #[test]
    fn terminal_back_removes_the_file() {
        let edit = edited("text");
        let path = edit.file.path.clone();
        assert_eq!(
            finish("old", Ok(edit), Ok(())).unwrap(),
            Ok("text".to_string())
        );
        assert!(!path.exists());
    }

    #[test]
    fn terminal_lost_after_an_edit_keeps_the_file() {
        let err = finish("old", Ok(edited("my note")), lost_terminal()).unwrap_err();
        let Error::EditKept { path, source } = &err else {
            panic!("not kept: {err:?}");
        };
        assert_eq!(source.to_string(), "no tty");
        assert_eq!(fs::read_to_string(path).unwrap(), "my note");
        assert!(err.to_string().ends_with(&path.display().to_string()));
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn terminal_lost_after_a_kept_edit_names_its_file() {
        let kept = Failure::Kept {
            path: PathBuf::from("/tmp/kept.md"),
            reason: "not valid UTF-8".to_string(),
        };
        let err = finish("old", Err(kept), lost_terminal()).unwrap_err();
        assert!(
            matches!(&err, Error::EditKept { path, .. } if path == &PathBuf::from("/tmp/kept.md")),
            "{err:?}"
        );
    }

    #[test]
    fn terminal_lost_with_no_edit_keeps_the_text_as_it_was() {
        // The body may hold unsaved changes made in the app.
        let failure = Failure::Message("vi failed".to_string());
        let err = finish("unsaved body", Err(failure), lost_terminal()).unwrap_err();
        let Error::EditKept { path, .. } = &err else {
            panic!("not kept: {err:?}");
        };
        assert_eq!(fs::read_to_string(path).unwrap(), "unsaved body\n");
        fs::remove_file(path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_editor_changes_nothing() {
        let message = |failure| match failure {
            Failure::Message(text) => text,
            Failure::Kept { .. } => panic!("nothing to keep: {failure:?}"),
        };
        let err = message(edit_file(&sh("exit 3"), "text").unwrap_err());
        assert_eq!(err, "sh failed: exit status: 3");
        let err = message(edit_file(&["no-such-editor-xyz".to_string()], "text").unwrap_err());
        assert!(err.starts_with("Cannot run no-such-editor-xyz"), "{err}");
        assert_eq!(
            message(edit_file(&[], "text").unwrap_err()),
            "No editor: set $EDITOR"
        );
    }

    #[cfg(unix)]
    #[test]
    fn an_editor_failing_after_saving_keeps_the_file() {
        let failure = edit_file(&sh(r#"echo more >> "$0"; exit 1"#), "text").unwrap_err();
        let Failure::Kept { path, reason } = failure else {
            panic!("not kept: {failure:?}");
        };
        assert_eq!(reason, "sh failed: exit status: 1");
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "text\nmore\n",
            "the user's text is still there"
        );
        fs::remove_file(path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn an_editor_failing_with_another_line_ending_keeps_nothing() {
        // Saved again unchanged, but without the final newline or with
        // `\r\n` (vim's `noeol`, `ff=dos`): nothing was typed.
        for script in [
            r#"printf text > "$0"; exit 1"#,
            r#"printf 'text\r\n' > "$0"; exit 1"#,
        ] {
            let failure = edit_file(&sh(script), "text").unwrap_err();
            assert_eq!(
                failure,
                Failure::Message("sh failed: exit status: 1".to_string()),
                "{script}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn an_editor_failing_with_an_unreadable_file_keeps_it() {
        // A directory where the file was: still there, but not readable as
        // a file (a `chmod 000` would still be readable when run as root).
        let failure = edit_file(&sh(r#"rm "$0"; mkdir "$0"; exit 1"#), "text").unwrap_err();
        let Failure::Kept { path, reason } = failure else {
            panic!("not kept: {failure:?}");
        };
        assert_eq!(reason, "sh failed: exit status: 1");
        fs::remove_dir(path).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn an_editor_failing_after_removing_the_file_keeps_nothing() {
        let failure = edit_file(&sh(r#"rm "$0"; exit 1"#), "text").unwrap_err();
        assert_eq!(
            failure,
            Failure::Message("sh failed: exit status: 1".to_string())
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_removed_file_is_not_said_to_be_kept() {
        let failure = edit_file(&sh(r#"rm "$0""#), "text").unwrap_err();
        let Failure::Message(text) = failure else {
            panic!("nothing to keep: {failure:?}");
        };
        assert!(text.starts_with("Cannot read the edited note"), "{text}");
    }

    #[cfg(unix)]
    #[test]
    fn an_unreadable_edit_keeps_the_file() {
        // Not UTF-8: saved by the editor, but it cannot be read back as text.
        let failure = edit_file(&sh(r#"printf 'kept\377' > "$0""#), "text").unwrap_err();
        let Failure::Kept { path, reason } = failure else {
            panic!("not kept: {failure:?}");
        };
        assert!(reason.contains("UTF-8"), "{reason}");
        assert_eq!(
            fs::read(&path).unwrap(),
            b"kept\xff",
            "the user's text is still there"
        );
        fs::remove_file(path).unwrap();
    }
}
