//! One note, read-only, in a floating window over the problems screen.
//!
//! j/k scroll; Esc, q or Enter close.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout};
use ratatui::text::Line;
use ratatui::widgets::{Padding, Paragraph, Wrap};
use ratatui::{DefaultTerminal, Frame};

use super::notes_view::note_lines;
use super::popup::{hints, popup_frame};
use super::theme::{ACCENT, DIM, fg};
use super::{is_cancel, read_key};
use crate::app::App;
use crate::error::Result;
use crate::model::Note;

/// Widest the window gets; it takes 4/5 of the screen up to this.
const MAX_COLS: u16 = 100;

/// Show `note` over `background` until it is closed.
pub fn show(
    terminal: &mut DefaultTerminal,
    mut background: impl FnMut(&mut Frame),
    app: &App,
    note: &Note,
) -> Result<()> {
    let mut popup = NotePopup::default();
    loop {
        terminal.draw(|frame| {
            background(frame);
            popup.draw(frame, app, note);
        })?;
        let Some(key) = read_key()? else { continue };
        if popup.handle_key(key) {
            return Ok(());
        }
    }
}

#[derive(Default)]
struct NotePopup {
    /// First text row shown.
    scroll: usize,
    /// Last frame: the largest `scroll` that still fills the window, and the
    /// rows of text shown (for PageUp / PageDown).
    max_scroll: usize,
    rows: usize,
}

impl NotePopup {
    /// Apply a key. Returns true to close.
    fn handle_key(&mut self, key: KeyEvent) -> bool {
        if is_cancel(key) {
            return true;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return false;
        }
        let page = self.rows.saturating_sub(1).max(1) as isize;
        match key.code {
            KeyCode::Char('q') | KeyCode::Enter => return true,
            KeyCode::Char('j') | KeyCode::Down => self.scroll_by(1),
            KeyCode::Char('k') | KeyCode::Up => self.scroll_by(-1),
            KeyCode::PageDown | KeyCode::Char(' ') => self.scroll_by(page),
            KeyCode::PageUp => self.scroll_by(-page),
            KeyCode::Char('g') | KeyCode::Home => self.scroll = 0,
            KeyCode::Char('G') | KeyCode::End => self.scroll = self.max_scroll,
            _ => {}
        }
        false
    }

    fn scroll_by(&mut self, delta: isize) {
        self.scroll = self
            .scroll
            .saturating_add_signed(delta)
            .min(self.max_scroll);
    }

    fn draw(&mut self, frame: &mut Frame, app: &App, note: &Note) {
        let screen = frame.area();
        let width = (screen.width * 4 / 5).clamp(40, MAX_COLS);
        let height = screen.height * 4 / 5;
        let inner = popup_frame(
            frame,
            height,
            width,
            ACCENT,
            "Note",
            Padding::new(2, 2, 1, 0),
        );
        let [text, _, bar] = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(inner);

        let para = Paragraph::new(note_lines(app, note)).wrap(Wrap { trim: false });
        // Rows the text takes once wrapped: scrolling stops at its end.
        let total = para.line_count(text.width);
        self.rows = usize::from(text.height);
        self.max_scroll = total.saturating_sub(self.rows);
        self.scroll = self.scroll.min(self.max_scroll);
        frame.render_widget(para.scroll((self.scroll as u16, 0)), text);

        frame.render_widget(
            hints(&[("j/k", "scroll", ACCENT), ("esc", "close", ACCENT)]),
            bar,
        );
        if self.max_scroll > 0 {
            // Where we are: "rows 1–20 of 45".
            let last = (self.scroll + self.rows).min(total);
            let at = format!("rows {}–{last} of {total}", self.scroll + 1);
            frame.render_widget(Line::styled(at, fg(DIM)).right_aligned(), bar);
        }
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::db;

    fn render(popup: &mut NotePopup, app: &App, note: &Note, rows: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, rows)).unwrap();
        terminal.draw(|f| popup.draw(f, app, note)).unwrap();
        let buf = terminal.backend().buffer();
        (0..rows)
            .map(|y| (0..100).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::from(code)
    }

    fn long_note() -> Note {
        let body: Vec<String> = (1..=40).map(|i| format!("line {i}")).collect();
        Note {
            title: "Segment tree".into(),
            body: body.join("\n"),
            ..Note::default()
        }
    }

    #[test]
    fn shows_the_note_with_hints() {
        let app = App::new(db::open_in_memory().unwrap()).unwrap();
        let note = Note {
            title: "Segment tree".into(),
            body: "Push the pending update down.".into(),
            ..Note::default()
        };
        let screen = render(&mut NotePopup::default(), &app, &note, 24);
        println!("{screen}");
        assert!(screen.contains("╭─ Note "));
        assert!(screen.contains("Segment tree") && screen.contains("Push the pending"));
        assert!(screen.contains("j/k scroll   esc close"));
        assert!(!screen.contains("rows "), "it fits: no position");
    }

    #[test]
    fn scrolls_to_the_end_and_no_further() {
        let app = App::new(db::open_in_memory().unwrap()).unwrap();
        let note = long_note();
        let mut popup = NotePopup::default();
        let screen = render(&mut popup, &app, &note, 24);
        println!("{screen}");
        // 6 header lines + 40 body lines. 24 rows: a window 19 high; minus
        // borders, top padding, gap and hints, 14 rows of text.
        assert_eq!(popup.rows, 14);
        assert_eq!(popup.max_scroll, 46 - 14);
        assert!(screen.contains("rows 1–14 of 46"));

        popup.handle_key(key(KeyCode::Char('j')));
        assert_eq!(popup.scroll, 1);
        popup.handle_key(key(KeyCode::Char('G')));
        let screen = render(&mut popup, &app, &note, 24);
        assert!(screen.contains("line 40") && screen.contains("rows 33–46 of 46"));
        popup.handle_key(key(KeyCode::Char('j'))); // already at the end
        assert_eq!(popup.scroll, popup.max_scroll);
        popup.handle_key(key(KeyCode::PageUp));
        assert_eq!(popup.scroll, popup.max_scroll - 13);
        popup.handle_key(key(KeyCode::Char('g')));
        assert_eq!(popup.scroll, 0);
    }

    #[test]
    fn closing_keys() {
        let mut popup = NotePopup::default();
        for code in [KeyCode::Esc, KeyCode::Char('q'), KeyCode::Enter] {
            assert!(popup.handle_key(key(code)));
        }
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(popup.handle_key(ctrl_c));
        assert!(!popup.handle_key(key(KeyCode::Char('x'))));
    }
}
