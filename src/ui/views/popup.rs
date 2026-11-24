//! Modal popups: each runs its own key loop until answered.
//!
//! Every frame a popup first calls `background` to repaint whatever is
//! underneath (so a terminal resize keeps the screen right), then draws
//! itself on top.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Color, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Padding, Paragraph};
use ratatui::{DefaultTerminal, Frame};

use crate::error::Result;
use crate::ui::render::text::{fit, width};
use crate::ui::theme::{ACCENT, DIM, RED, bold, fg, rounded_box};
use crate::ui::widgets::text_input::TextInput;
use crate::ui::{is_cancel, read_key};

/// Blank a `height` x `width` rectangle centred on the screen and draw a
/// rounded border with a title. Returns the area inside it, 2 columns from
/// the sides and 1 row from the top.
pub fn popup_box(frame: &mut Frame, height: u16, width: u16, border: Color, title: &str) -> Rect {
    popup_frame(
        frame,
        height,
        width,
        border,
        title,
        Padding::new(2, 2, 1, 0),
    )
}

/// Same as `popup_box`, with the given space between border and content.
pub fn popup_frame(
    frame: &mut Frame,
    height: u16,
    width: u16,
    border: Color,
    title: &str,
    padding: Padding,
) -> Rect {
    let screen = frame.area();
    let (w, h) = (width.min(screen.width), height.min(screen.height));
    let area = Rect {
        x: screen.x + (screen.width - w) / 2,
        y: screen.y + (screen.height - h) / 2,
        width: w,
        height: h,
    };
    frame.render_widget(Clear, area); // erase what the background drew there
    let block = rounded_box(title, border).padding(padding);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// "key label   key label" hints for the bottom row of a popup.
pub fn hints(pairs: &[(&'static str, &'static str, Color)]) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, &(key, label, color)) in pairs.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("   "));
        }
        spans.push(Span::styled(key, bold(color)));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(label, fg(DIM)));
    }
    Line::from(spans)
}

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
    matches!(key.code, KeyCode::Char('y' | 'Y')) && !key.modifiers.contains(KeyModifiers::CONTROL)
}

fn draw_confirm(frame: &mut Frame, title: &str, question: &str) {
    let inner = popup_box(frame, 7, 52, RED, title);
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
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return Unsaved::Keep;
    }
    match key.code {
        KeyCode::Char('y' | 'Y') => Unsaved::Save,
        KeyCode::Char('n' | 'N') => Unsaved::Discard,
        _ => Unsaved::Keep,
    }
}

fn draw_unsaved(frame: &mut Frame) {
    let inner = popup_box(frame, 6, 52, ACCENT, "Unsaved changes");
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
    let inner = popup_box(frame, 7, 56, ACCENT, title);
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
        assert!(!is_yes(k('n')) && !is_yes(KeyEvent::from(KeyCode::Enter)));
        assert!(!is_yes(KeyEvent::new(
            KeyCode::Char('y'),
            KeyModifiers::CONTROL
        )));
    }

    #[test]
    fn unsaved_answers() {
        let k = |c| KeyEvent::from(KeyCode::Char(c));
        assert_eq!(unsaved_answer(k('y')), Unsaved::Save);
        assert_eq!(unsaved_answer(k('n')), Unsaved::Discard);
        assert_eq!(unsaved_answer(KeyEvent::from(KeyCode::Esc)), Unsaved::Keep);
        assert_eq!(unsaved_answer(k('x')), Unsaved::Keep);
        let ctrl_n = KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL);
        assert_eq!(unsaved_answer(ctrl_n), Unsaved::Keep);

        let screen = render(draw_unsaved);
        assert!(screen.contains("Unsaved changes") && screen.contains("Save the changes?"));
        assert!(screen.contains("y save   n discard   esc keep editing"));
    }

    #[test]
    fn popup_fits_a_small_screen() {
        let mut terminal = Terminal::new(TestBackend::new(30, 5)).unwrap();
        terminal
            .draw(|f| {
                let inner = popup_box(f, 7, 52, RED, "t");
                assert!(inner.width <= 30 && inner.height <= 5);
            })
            .unwrap();
    }
}
