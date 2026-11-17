//! A one-line text field.

use ratatui::Frame;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use super::theme::char_width;

/// Longest text a field accepts, in characters.
const MAX_CHARS: usize = 200;

/// One-line text field. The text is kept as characters, so the cursor moves
/// by characters ("ñ" is one step, not two bytes) and widths are measured in
/// terminal columns. A text longer than the field scrolls horizontally.
#[derive(Debug, Clone, Default)]
pub struct TextInput {
    chars: Vec<char>,
    /// Insertion point, 0..=chars.len().
    cursor: usize,
    /// First visible character.
    scroll: usize,
}

impl TextInput {
    /// A field holding `text` (cut at MAX_CHARS), cursor at the end.
    pub fn new(text: &str) -> Self {
        let chars: Vec<char> = text.chars().take(MAX_CHARS).collect();
        TextInput {
            cursor: chars.len(),
            chars,
            scroll: 0,
        }
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    /// Apply an editing key: printable characters are inserted; Backspace,
    /// Delete, Left / Right, Home / End (also Ctrl-A / Ctrl-E) and Ctrl-U
    /// (clear) edit. Returns true if the key was used, false for anything
    /// else (Enter, Esc, Tab...), which the caller handles.
    pub fn handle_key(&mut self, key: KeyEvent) -> bool {
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let alt = key.modifiers.contains(KeyModifiers::ALT);
        let len = self.chars.len();

        match (key.code, ctrl) {
            (KeyCode::Backspace, _) | (KeyCode::Char('h'), true) => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                    self.chars.remove(self.cursor);
                }
            }
            (KeyCode::Delete, _) => {
                if self.cursor < len {
                    self.chars.remove(self.cursor);
                }
            }
            (KeyCode::Left, _) => self.cursor = self.cursor.saturating_sub(1),
            (KeyCode::Right, _) => self.cursor = (self.cursor + 1).min(len),
            (KeyCode::Home, _) | (KeyCode::Char('a'), true) => self.cursor = 0,
            (KeyCode::End, _) | (KeyCode::Char('e'), true) => self.cursor = len,
            (KeyCode::Char('u'), true) => *self = TextInput::default(),
            (KeyCode::Char(c), false) if !alt && !c.is_control() => {
                if len < MAX_CHARS {
                    // Vec::insert shifts the tail right: C's memmove.
                    self.chars.insert(self.cursor, c);
                    self.cursor += 1;
                }
            }
            _ => return false,
        }
        true
    }

    /// Draw the field in `area` (one row). When focused, the cursor is shown
    /// as a reverse-video cell. Updates the scroll to keep it visible.
    pub fn render(&mut self, frame: &mut Frame, area: Rect, style: Style, focused: bool) {
        let width = usize::from(area.width);
        if width == 0 {
            return;
        }

        // Scroll so the cursor cell (1 column) fits inside the field.
        self.scroll = self.scroll.min(self.cursor);
        while self.scroll < self.cursor && 1 + self.columns(self.scroll, self.cursor) > width {
            self.scroll += 1;
        }

        let cursor_style = style.add_modifier(Modifier::REVERSED);
        let mut spans = Vec::new();
        let mut used = 0;
        for (i, &c) in self.chars.iter().enumerate().skip(self.scroll) {
            let w = char_width(c);
            if used + w > width {
                break;
            }
            let s = if focused && i == self.cursor {
                cursor_style
            } else {
                style
            };
            spans.push(Span::styled(c.to_string(), s));
            used += w;
        }
        // Cursor after the last character: a reverse-video blank.
        if focused && self.cursor == self.chars.len() && used < width {
            spans.push(Span::styled(" ", cursor_style));
        }
        // The line's style also paints the empty part of the field.
        frame.render_widget(Line::from(spans).style(style), area);
    }

    /// Columns taken by the characters in from..to.
    fn columns(&self, from: usize, to: usize) -> usize {
        self.chars[from..to].iter().map(|&c| char_width(c)).sum()
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::from(code)
    }

    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    fn type_text(t: &mut TextInput, s: &str) {
        for c in s.chars() {
            assert!(t.handle_key(key(KeyCode::Char(c))));
        }
    }

    #[test]
    fn typing() {
        let mut t = TextInput::default();
        assert_eq!((t.chars.len(), t.cursor, t.text()), (0, 0, String::new()));

        type_text(&mut t, "Año");
        assert_eq!((t.chars.len(), t.cursor), (3, 3)); // characters, not bytes
        assert_eq!(t.text(), "Año");

        // Insert in the middle.
        assert!(t.handle_key(key(KeyCode::Left)));
        assert!(t.handle_key(key(KeyCode::Left)));
        type_text(&mut t, "x");
        assert_eq!(t.text(), "Axño");
        assert_eq!(t.cursor, 2);
    }

    #[test]
    fn deleting() {
        let mut t = TextInput::new("abcd");
        assert_eq!(t.cursor, 4);
        assert!(t.handle_key(key(KeyCode::Backspace)));
        assert_eq!(t.text(), "abc");
        assert!(t.handle_key(ctrl('h'))); // Backspace in some terminals
        assert_eq!(t.text(), "ab");

        assert!(t.handle_key(key(KeyCode::Home)));
        assert_eq!(t.cursor, 0);
        assert!(t.handle_key(key(KeyCode::Backspace))); // nothing before: no-op
        assert_eq!(t.text(), "ab");
        assert!(t.handle_key(key(KeyCode::Delete)));
        assert_eq!((t.text().as_str(), t.cursor), ("b", 0));

        assert!(t.handle_key(ctrl('e')));
        assert_eq!(t.cursor, 1);
        assert!(t.handle_key(key(KeyCode::Delete))); // nothing after: no-op
        assert_eq!(t.text(), "b");
        assert!(t.handle_key(ctrl('a')));
        assert_eq!(t.cursor, 0);

        assert!(t.handle_key(ctrl('u'))); // clears
        assert_eq!((t.text().as_str(), t.cursor), ("", 0));
    }

    #[test]
    fn keys_for_the_caller_change_nothing() {
        let mut t = TextInput::new("x");
        for k in [
            key(KeyCode::Enter),
            key(KeyCode::Esc),
            key(KeyCode::Tab),
            key(KeyCode::Up),
            ctrl('s'),
            KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT),
        ] {
            assert!(!t.handle_key(k), "{k:?}");
        }
        assert_eq!(t.text(), "x");
    }

    #[test]
    fn shift_still_types() {
        let mut t = TextInput::default();
        assert!(t.handle_key(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT)));
        assert_eq!(t.text(), "A");
    }

    #[test]
    fn limit() {
        let mut t = TextInput::default();
        type_text(&mut t, &"a".repeat(MAX_CHARS + 10));
        assert_eq!(t.chars.len(), MAX_CHARS); // extra characters are ignored
        assert_eq!(TextInput::new(&"b".repeat(300)).chars.len(), MAX_CHARS);
    }

    /// Draw the field in a 1-row terminal of `cols` columns; returns the
    /// text and the column of the reverse-video cursor.
    fn draw(t: &mut TextInput, cols: u16) -> (String, Option<u16>) {
        let mut terminal = Terminal::new(TestBackend::new(cols, 1)).unwrap();
        terminal
            .draw(|f| t.render(f, f.area(), Style::new(), true))
            .unwrap();
        let buf = terminal.backend().buffer();
        let text = (0..cols).map(|x| buf[(x, 0)].symbol()).collect();
        let cursor = (0..cols).find(|&x| buf[(x, 0)].modifier.contains(Modifier::REVERSED));
        (text, cursor)
    }

    #[test]
    fn scrolls_to_keep_the_cursor_visible() {
        let mut t = TextInput::new("abcdefghij");
        // 10 characters + the cursor cell in 6 columns: the end is shown.
        assert_eq!(draw(&mut t, 6), ("fghij ".into(), Some(5)));

        t.handle_key(key(KeyCode::Home));
        assert_eq!(draw(&mut t, 6), ("abcdef".into(), Some(0)));

        let mut short = TextInput::new("ab");
        assert_eq!(draw(&mut short, 6), ("ab    ".into(), Some(2)));
    }
}
