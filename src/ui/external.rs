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

use crate::error::Result;
use crate::ui::render::formula;

/// Edit `text` in the user's editor. `Ok(Ok(text))`: the edited text;
/// `Ok(Err(message))`: the editor could not run or failed, and the text did
/// not change. `Err` only if the terminal could not be taken back.
pub fn edit(
    terminal: &mut DefaultTerminal,
    text: &str,
) -> Result<std::result::Result<String, String>> {
    let visual = std::env::var("VISUAL").ok();
    let editor = std::env::var("EDITOR").ok();
    let command = editor_command(visual, editor);

    // Hand the terminal over: the editor needs it as a normal one.
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    let result = edit_file(&command, text);

    // And take it back. The editor drew over everything: clear the screen
    // and forget the last frame, so the next one is drawn whole. (Not
    // `terminal.clear()`: it asks the terminal where the cursor is, and
    // fails if no answer comes in time.)
    enable_raw_mode()?;
    execute!(io::stdout(), EnterAlternateScreen)?;
    terminal.hide_cursor()?;
    let size = terminal.size()?;
    terminal.resize(Rect::new(0, 0, size.width, size.height))?;
    // The images sent before may be gone: send them again when shown.
    formula::forget();
    Ok(result)
}

/// The editor to run, with its arguments ("code --wait"): `$VISUAL`, else
/// `$EDITOR`, else vi (Notepad on Windows). Empty values are skipped.
fn editor_command(visual: Option<String>, editor: Option<String>) -> Vec<String> {
    let fallback = if cfg!(windows) { "notepad" } else { "vi" };
    [visual, editor]
        .into_iter()
        .flatten()
        .find(|v| !v.trim().is_empty())
        .unwrap_or_else(|| fallback.to_string())
        .split_whitespace()
        .map(String::from)
        .collect()
}

/// Write `text` to a temporary file, run `command` on it and read it back.
fn edit_file(command: &[String], text: &str) -> std::result::Result<String, String> {
    let (program, args) = command
        .split_first()
        .ok_or("No editor: set $EDITOR".to_string())?;
    let (temp, mut file) =
        TempFile::create().map_err(|e| format!("Cannot create a temporary file: {e}"))?;
    // Ending with a newline, as editors save text files.
    file.write_all(format!("{text}\n").as_bytes())
        .and_then(|()| file.sync_all())
        .map_err(|e| format!("Cannot write the temporary file: {e}"))?;
    drop(file);

    let status = Command::new(program)
        .args(args)
        .arg(&temp.path)
        .status()
        .map_err(|e| format!("Cannot run {program}: {e}"))?;
    if !status.success() {
        // Short: it shares the key bar with the hints.
        return Err(format!("{program} failed: {status}"));
    }
    let edited =
        fs::read_to_string(&temp.path).map_err(|e| format!("Cannot read the edited note: {e}"))?;
    // Remove the final newline added above (or by the editor).
    let edited = edited
        .strip_suffix("\r\n")
        .or_else(|| edited.strip_suffix('\n'))
        .unwrap_or(&edited);
    Ok(edited.to_string())
}

/// A temporary file, removed when this is dropped (whatever happens).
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

    /// A shell command as an editor: `script` runs with the file as `$0`.
    #[cfg(unix)]
    fn sh(script: &str) -> Vec<String> {
        vec!["sh".into(), "-c".into(), script.into()]
    }

    #[cfg(unix)]
    #[test]
    fn edited_text_comes_back() {
        // Saved without changes: exactly the same text.
        assert_eq!(edit_file(&sh("true"), "a\n\nb").unwrap(), "a\n\nb");
        // A line added, the way an editor saves it (with a final newline).
        assert_eq!(
            edit_file(&sh(r#"echo more >> "$0""#), "a").unwrap(),
            "a\nmore"
        );
        // Replaced, without a final newline.
        assert_eq!(
            edit_file(&sh(r#"printf new > "$0""#), "old").unwrap(),
            "new"
        );
    }

    #[cfg(unix)]
    #[test]
    fn the_file_is_private_and_removed() {
        // The "editor" writes the file's path and permissions into it.
        let script = r#"printf '%s %s' "$0" "$(ls -l "$0" | cut -c1-10)" > "$0""#;
        let out = edit_file(&sh(script), "secret").unwrap();
        let (path, mode) = out.split_once(' ').unwrap();
        assert!(path.ends_with(".md"));
        assert_eq!(mode, "-rw-------");
        assert!(!std::path::Path::new(path).exists(), "removed afterwards");
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_editor_changes_nothing() {
        let err = edit_file(&sh("exit 3"), "text").unwrap_err();
        assert_eq!(err, "sh failed: exit status: 3");
        let err = edit_file(&["no-such-editor-xyz".to_string()], "text").unwrap_err();
        assert!(err.starts_with("Cannot run no-such-editor-xyz"), "{err}");
        assert_eq!(
            edit_file(&[], "text").unwrap_err(),
            "No editor: set $EDITOR"
        );
    }
}
