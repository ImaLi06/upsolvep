//! The `?` help: every key for where the user is, taken from the key
//! tables and grouped by section, in a popup over the screen.
//!
//! j/k scroll when it does not fit; Esc, q, ?, Enter or Ctrl-C close.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::{DefaultTerminal, Frame};

use crate::error::Result;
use crate::ui::keymap::{HelpRow, Section};
use crate::ui::render::text::{fit, width};
use crate::ui::theme::{ACCENT, DIM, bold, fg};
use crate::ui::widgets::frame::{BOX_PADDING, hints, popup_frame};
use crate::ui::{is_cancel, read_key};

/// Width of the popup, less on a narrower screen.
const WIDTH: u16 = 60;
/// Columns the frame takes beside the text: borders and padding.
const FRAME_COLS: u16 = 2 + 4;
/// Rows the frame takes around the text: borders, top padding, the blank
/// row and the hints row.
const FRAME_ROWS: u16 = 2 + 1 + 1 + 1;
/// Columns between the keys and what they do.
const GAP: usize = 2;

/// The keys every screen shares (handled by `Ui`, not by a view).
const SCREEN_ROWS: &[HelpRow] = &[
    HelpRow {
        shown: "1",
        label: "problems screen",
        section: Section::Screens,
    },
    HelpRow {
        shown: "2",
        label: "notes screen",
        section: Section::Screens,
    },
    HelpRow {
        shown: "Tab Shift-Tab",
        label: "the other screen",
        section: Section::Screens,
    },
    HelpRow {
        shown: "Ctrl-C",
        label: "quit",
        section: Section::Screens,
    },
];

/// What the help lists for one place, and the smallest terminal the screen
/// under it fits in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    title: String,
    rows: Vec<HelpRow>,
    min_cols: u16,
    min_rows: u16,
}

impl Page {
    /// A page titled "Keys · `place`": `rows`, then the keys every screen
    /// shares. `(min_cols, min_rows)` is the screen's minimum size: below
    /// it the popup draws nothing, as the screen says it is too small.
    pub fn new(
        place: &str,
        rows: impl IntoIterator<Item = HelpRow>,
        (min_cols, min_rows): (u16, u16),
    ) -> Self {
        let mut rows: Vec<HelpRow> = rows.into_iter().collect();
        rows.extend_from_slice(SCREEN_ROWS);
        Page {
            title: format!("Keys · {place}"),
            rows,
            min_cols,
            min_rows,
        }
    }

    /// The page as lines at most `cols` wide: each section with rows, in
    /// `Section::ALL` order, as a bold heading and its rows, with a blank
    /// line between sections. The keys are padded to one column.
    fn lines(&self, cols: usize) -> Vec<Line<'static>> {
        let key_cols = self.rows.iter().map(|r| width(r.shown)).max().unwrap_or(0);
        let label_cols = cols.saturating_sub(key_cols + GAP);
        let mut lines = Vec::new();
        for section in Section::ALL {
            let mut rows = self.rows.iter().filter(|r| r.section == section).peekable();
            if rows.peek().is_none() {
                continue;
            }
            if !lines.is_empty() {
                lines.push(Line::raw(""));
            }
            let heading = Style::new().add_modifier(Modifier::BOLD);
            lines.push(Line::styled(section.title(), heading));
            for r in rows {
                let pad = " ".repeat(key_cols - width(r.shown) + GAP);
                lines.push(Line::from(vec![
                    Span::styled(r.shown, bold(ACCENT)),
                    Span::raw(pad),
                    Span::styled(fit(r.label, label_cols), fg(DIM)),
                ]));
            }
        }
        lines
    }
}

/// Show `page` over `background` until it is closed.
pub fn show(
    terminal: &mut DefaultTerminal,
    mut background: impl FnMut(&mut Frame),
    page: &Page,
) -> Result<()> {
    let mut popup = HelpPopup::default();
    loop {
        terminal.draw(|frame| {
            background(frame);
            popup.draw(frame, page);
        })?;
        let Some(key) = read_key()? else { continue };
        if popup.handle_key(key) {
            return Ok(());
        }
    }
}

#[derive(Default)]
struct HelpPopup {
    /// First row shown.
    scroll: usize,
    /// Last frame: the largest `scroll` that still fills the popup, and the
    /// rows shown (for PageUp / PageDown).
    max_scroll: usize,
    rows: usize,
}

impl HelpPopup {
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
            KeyCode::Char('q' | '?') | KeyCode::Enter => return true,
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

    /// The popup: as high as the page, at most the screen minus 2 rows;
    /// "rows 1–7 of 24" at the bottom when it does not fit.
    fn draw(&mut self, frame: &mut Frame, page: &Page) {
        let screen = frame.area();
        if screen.width < page.min_cols || screen.height < page.min_rows {
            return; // the screen under it says it is too small
        }
        let popup_cols = WIDTH.min(screen.width);
        let lines = page.lines(usize::from(popup_cols.saturating_sub(FRAME_COLS)));
        let total = lines.len();
        let content = u16::try_from(total).unwrap_or(u16::MAX);
        let height = content
            .saturating_add(FRAME_ROWS)
            .min(screen.height.saturating_sub(2));
        let inner = popup_frame(frame, height, popup_cols, ACCENT, &page.title, BOX_PADDING);
        let [text, _, bar] = Layout::vertical([
            Constraint::Fill(1),
            Constraint::Length(1),
            Constraint::Length(1),
        ])
        .areas(inner);

        self.rows = usize::from(text.height);
        self.max_scroll = total.saturating_sub(self.rows);
        self.scroll = self.scroll.min(self.max_scroll);
        let shown: Vec<Line> = lines.into_iter().skip(self.scroll).collect();
        frame.render_widget(Paragraph::new(shown), text);

        if self.max_scroll == 0 {
            frame.render_widget(hints(&[("esc", "close", ACCENT)]), bar);
            return;
        }
        let keys = hints(&[("j/k", "scroll", ACCENT), ("esc", "close", ACCENT)]);
        let keys_cols: usize = keys.spans.iter().map(|s| width(&s.content)).sum();
        frame.render_widget(keys, bar);
        // Where we are: "rows 1–7 of 24". Left out when it would cover the
        // hints (the notes screen goes down to 40 columns).
        let last = (self.scroll + self.rows).min(total);
        let at = format!("rows {}–{last} of {total}", self.scroll + 1);
        if keys_cols + 1 + width(&at) <= usize::from(bar.width) {
            frame.render_widget(Line::styled(at, fg(DIM)).right_aligned(), bar);
        }
    }
}

/// `page` drawn alone on a `cols` x `rows` screen, as text: for the tests
/// of the views that build pages.
#[cfg(test)]
pub fn render(page: &Page, cols: u16, rows: u16) -> String {
    let mut terminal = ratatui::Terminal::new(ratatui::backend::TestBackend::new(cols, rows))
        .expect("a test backend never fails");
    terminal
        .draw(|f| HelpPopup::default().draw(f, page))
        .expect("a test backend never fails");
    let buf = terminal.backend().buffer();
    (0..rows)
        .map(|y| (0..cols).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    fn render(popup: &mut HelpPopup, page: &Page, cols: u16, rows: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(cols, rows)).unwrap();
        terminal.draw(|f| popup.draw(f, page)).unwrap();
        let buf = terminal.backend().buffer();
        (0..rows)
            .map(|y| (0..cols).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::from(code)
    }

    /// A page of three rows in two sections, then the shared ones.
    fn page() -> Page {
        let rows = [
            HelpRow {
                shown: "j ↓",
                label: "down",
                section: Section::Move,
            },
            HelpRow {
                shown: "t",
                label: "hide / show topics",
                section: Section::Problems,
            },
            HelpRow {
                shown: "e Enter",
                label: "edit",
                section: Section::Problems,
            },
        ];
        Page::new("Problems", rows, (80, 14))
    }

    #[test]
    fn sections_in_order_with_keys_in_one_column() {
        let lines: Vec<String> = page()
            .lines(54)
            .iter()
            .map(|l| {
                let text: String = l.spans.iter().map(|s| s.content.as_ref()).collect();
                text.trim_end().to_string()
            })
            .collect();
        assert_eq!(
            lines,
            [
                "Move",
                "j ↓            down",
                "",
                "Problems",
                "t              hide / show topics",
                "e Enter        edit",
                "",
                "Screens",
                "1              problems screen",
                "2              notes screen",
                "Tab Shift-Tab  the other screen",
                "Ctrl-C         quit",
            ]
        );
    }

    #[test]
    fn a_page_that_fits_shows_it_all() {
        let mut popup = HelpPopup::default();
        let screen = render(&mut popup, &page(), 80, 24);
        println!("{screen}");
        assert!(screen.contains("╭─ Keys · Problems "));
        assert!(screen.contains("t              hide / show topics"));
        assert!(screen.contains("Ctrl-C         quit"));
        assert!(screen.contains("esc close") && !screen.contains("j/k scroll"));
        assert!(!screen.contains("rows "), "it fits: no position");
        assert_eq!(popup.max_scroll, 0);
    }

    #[test]
    fn a_long_page_scrolls_to_the_end_and_no_further() {
        let mut popup = HelpPopup::default();
        let page = page();
        let screen = render(&mut popup, &page, 80, 14);
        println!("{screen}");
        // 14 rows: a popup 12 high; minus borders, top padding, blank row
        // and hints, 7 rows of the 12 lines.
        assert_eq!(popup.rows, 7);
        assert!(screen.contains("rows 1–7 of 12") && screen.contains("j/k scroll"));
        assert!(screen.contains("hide / show topics"));

        popup.handle_key(key(KeyCode::Char('j')));
        assert_eq!(popup.scroll, 1);
        popup.handle_key(key(KeyCode::Char('G')));
        let screen = render(&mut popup, &page, 80, 14);
        assert!(screen.contains("rows 6–12 of 12") && screen.contains("Ctrl-C         quit"));
        popup.handle_key(key(KeyCode::Char('j'))); // already at the end
        assert_eq!(popup.scroll, popup.max_scroll);
        popup.handle_key(key(KeyCode::Char('g')));
        assert_eq!(popup.scroll, 0);
    }

    #[test]
    fn below_the_screen_minimum_it_draws_nothing() {
        let screen = render(&mut HelpPopup::default(), &page(), 79, 24);
        assert!(!screen.contains("Keys"));
        let notes = Page::new("Notes", [], (40, 8));
        let screen = render(&mut HelpPopup::default(), &notes, 40, 8);
        println!("{screen}");
        assert!(
            screen.contains("Keys · Notes"),
            "the notes screen's own minimum"
        );
    }

    #[test]
    fn a_narrow_popup_drops_the_position_before_cutting_the_hints() {
        let mut popup = HelpPopup::default();
        let notes = Page::new("Notes", [], (40, 8));
        let screen = render(&mut popup, &notes, 40, 8);
        println!("{screen}");
        assert!(popup.max_scroll > 0, "it scrolls");
        assert!(screen.contains("j/k scroll   esc close"));
        assert!(!screen.contains("rows "), "no room for the position");
    }

    #[test]
    fn closing_keys() {
        let mut popup = HelpPopup::default();
        for code in [
            KeyCode::Esc,
            KeyCode::Char('q'),
            KeyCode::Char('?'),
            KeyCode::Enter,
        ] {
            assert!(popup.handle_key(key(code)), "{code:?}");
        }
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert!(popup.handle_key(ctrl_c));
        // ? typed with Shift, as terminals send it.
        assert!(popup.handle_key(KeyEvent::new(KeyCode::Char('?'), KeyModifiers::SHIFT)));
        assert!(!popup.handle_key(key(KeyCode::Char('x'))));
    }
}
