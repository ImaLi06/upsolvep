//! Modal popups: each runs its own key loop until answered.
//!
//! Every frame a popup first calls `background` to repaint whatever is
//! underneath (so a terminal resize keeps the screen right), then draws
//! itself on top.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Line;
use ratatui::widgets::Paragraph;
use ratatui::{DefaultTerminal, Frame};

use crate::error::Result;
use crate::ui::render::text::{fit, width};
use crate::ui::theme::{ACCENT, DIM, RED, fg};
use crate::ui::widgets::frame::{hints, popup_box};
use crate::ui::widgets::text_input::TextInput;
use crate::ui::{is_cancel, read_key};

/// Columns of the yes / no question box.
const CONFIRM_WIDTH: u16 = 52;
/// Rows of the yes / no question box; see `CONFIRM_WIDTH`.
const CONFIRM_HEIGHT: u16 = 7;
/// Columns of the "Unsaved changes" box.
const UNSAVED_WIDTH: u16 = 52;
/// Rows of the "Unsaved changes" box; see `UNSAVED_WIDTH`.
const UNSAVED_HEIGHT: u16 = 6;
/// Columns of the one-field text prompt (e.g. a filter name).
const PROMPT_WIDTH: u16 = 56;
/// Rows of the one-field text prompt; see `PROMPT_WIDTH`.
const PROMPT_HEIGHT: u16 = 7;

/* ---- Yes / no ------------------------------------------------------ */

/// Ask a yes / no question. Returns true for 'y', false for any other key.
pub fn confirm(
    terminal: &mut DefaultTerminal,
    mut background: impl FnMut(&mut Frame),
    title: &str,
    question: &str,
) -> Result<bool> {
    loop {
        terminal.draw(|frame| {
            background(frame);
            draw_confirm(frame, title, question);
        })?;
        if let Some(key) = read_key()? {
            return Ok(is_yes(key));
        }
        // No key (a resize): draw again at the new size.
    }
}

fn is_yes(key: KeyEvent) -> bool {
    matches!(key.code, KeyCode::Char('y' | 'Y')) && !has_ctrl_or_alt(key)
}

/// Ctrl or Alt held: such a key answers nothing (Alt-n is often what a
/// terminal sends for Esc followed by n).
fn has_ctrl_or_alt(key: KeyEvent) -> bool {
    key.modifiers
        .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
}

fn draw_confirm(frame: &mut Frame, title: &str, question: &str) {
    let inner = popup_box(frame, CONFIRM_HEIGHT, CONFIRM_WIDTH, RED, title);
    let lines = vec![
        Line::raw(fit(question, usize::from(inner.width))),
        Line::raw(""),
        hints(&[("y", "yes", RED), ("any key", "cancel", ACCENT)]),
    ];
    frame.render_widget(Paragraph::new(lines), inner);
}

/* ---- Unsaved changes ---------------------------------------------- */

/// The answer to "Save changes?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unsaved {
    Save,
    Discard,
    /// Keep editing: any other key, so a stray key loses nothing.
    Keep,
}

/// Ask what to do with unsaved changes before closing an editor: y saves,
/// n discards, anything else (Esc) goes back to editing.
pub fn unsaved(
    terminal: &mut DefaultTerminal,
    mut background: impl FnMut(&mut Frame),
) -> Result<Unsaved> {
    loop {
        terminal.draw(|frame| {
            background(frame);
            draw_unsaved(frame);
        })?;
        if let Some(key) = read_key()? {
            return Ok(unsaved_answer(key));
        }
    }
}

fn unsaved_answer(key: KeyEvent) -> Unsaved {
    if has_ctrl_or_alt(key) {
        return Unsaved::Keep;
    }
    match key.code {
        KeyCode::Char('y' | 'Y') => Unsaved::Save,
        KeyCode::Char('n' | 'N') => Unsaved::Discard,
        _ => Unsaved::Keep,
    }
}

fn draw_unsaved(frame: &mut Frame) {
    let inner = popup_box(
        frame,
        UNSAVED_HEIGHT,
        UNSAVED_WIDTH,
        ACCENT,
        "Unsaved changes",
    );
    let lines = vec![
        Line::raw("Save the changes?"),
        Line::raw(""),
        hints(&[
            ("y", "save", ACCENT),
            ("n", "discard", RED),
            ("esc", "keep editing", ACCENT),
        ]),
    ];
    frame.render_widget(Paragraph::new(lines), inner);
}

/* ---- One line of text --------------------------------------------- */

/// Ask for one line of text: `label` followed by an editable field. Enter
/// returns the text; Esc returns `None`. The caller validates the text.
pub fn prompt(
    terminal: &mut DefaultTerminal,
    mut background: impl FnMut(&mut Frame),
    title: &str,
    label: &str,
) -> Result<Option<String>> {
    let mut field = TextInput::default();
    loop {
        terminal.draw(|frame| {
            background(frame);
            draw_prompt(frame, title, label, &mut field);
        })?;
        let Some(key) = read_key()? else { continue };
        if is_cancel(key) {
            return Ok(None);
        }
        match key.code {
            KeyCode::Enter => return Ok(Some(field.text())),
            _ => {
                field.handle_key(key);
            }
        }
    }
}

fn draw_prompt(frame: &mut Frame, title: &str, label: &str, field: &mut TextInput) {
    let inner = popup_box(frame, PROMPT_HEIGHT, PROMPT_WIDTH, ACCENT, title);
    let label_cols = (width(label) + 2) as u16;
    let lines = vec![
        Line::styled(label.to_string(), fg(DIM)),
        Line::raw(""),
        hints(&[("enter", "save", ACCENT), ("esc", "cancel", ACCENT)]),
    ];
    frame.render_widget(Paragraph::new(lines), inner);

    let field_area = Rect {
        x: inner.x + label_cols,
        width: inner.width.saturating_sub(label_cols),
        height: 1,
        ..inner
    };
    field.render(frame, field_area, Style::new(), true);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    /// Text of a fake 80x12 screen after `draw`, on a background of dots.
    fn render(draw: impl FnOnce(&mut Frame)) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
        terminal
            .draw(|frame| {
                let dots = vec![Line::raw(".".repeat(80)); 12];
                frame.render_widget(Paragraph::new(dots), frame.area());
                draw(frame);
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        (0..12)
            .map(|y| (0..80).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn confirm_is_centred_on_top_of_the_background() {
        let screen = render(|f| draw_confirm(f, "Delete problem", "Delete \"Two Sum\"?"));
        println!("{screen}");
        let lines: Vec<&str> = screen.lines().collect();
        // 52 columns centred in 80: from column 14; 7 rows centred in 12: from row 2.
        assert!(lines[2][14..].starts_with("╭─ Delete problem ─"));
        assert!(lines[4].contains("│  Delete \"Two Sum\"?"));
        assert!(lines[6].contains("y yes   any key cancel"));
        assert!(lines[0].chars().all(|c| c == '.'), "background untouched");
        assert!(
            lines[5].starts_with("..............│ "),
            "popup area cleared"
        );
    }

    #[test]
    fn prompt_shows_label_and_field() {
        let mut field = TextInput::new("Graphs");
        let screen = render(|f| draw_prompt(f, "Save filter", "Name", &mut field));
        println!("{screen}");
        assert!(screen.contains("│  Name  Graphs"));
        assert!(screen.contains("enter save   esc cancel"));
    }

    #[test]
    fn only_y_means_yes() {
        let k = |c| KeyEvent::from(KeyCode::Char(c));
        assert!(is_yes(k('y')) && is_yes(k('Y')));
        // What a terminal sends for a capital: Shift is not Ctrl / Alt.
        assert!(is_yes(KeyEvent::new(
            KeyCode::Char('Y'),
            KeyModifiers::SHIFT
        )));
        assert!(!is_yes(k('n')) && !is_yes(KeyEvent::from(KeyCode::Enter)));
        for m in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
            assert!(!is_yes(KeyEvent::new(KeyCode::Char('y'), m)), "{m:?}-y");
        }
    }

    #[test]
    fn unsaved_answers() {
        let k = |c| KeyEvent::from(KeyCode::Char(c));
        assert_eq!(unsaved_answer(k('y')), Unsaved::Save);
        assert_eq!(unsaved_answer(k('n')), Unsaved::Discard);
        let shift = |c| KeyEvent::new(KeyCode::Char(c), KeyModifiers::SHIFT);
        assert_eq!(unsaved_answer(shift('Y')), Unsaved::Save);
        assert_eq!(unsaved_answer(shift('N')), Unsaved::Discard);
        assert_eq!(unsaved_answer(KeyEvent::from(KeyCode::Esc)), Unsaved::Keep);
        assert_eq!(unsaved_answer(k('x')), Unsaved::Keep);
        for m in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
            for c in ['y', 'n'] {
                let k = KeyEvent::new(KeyCode::Char(c), m);
                assert_eq!(unsaved_answer(k), Unsaved::Keep, "{m:?}-{c}");
            }
        }

        let screen = render(draw_unsaved);
        assert!(screen.contains("Unsaved changes") && screen.contains("Save the changes?"));
        assert!(screen.contains("y save   n discard   esc keep editing"));
    }
}
