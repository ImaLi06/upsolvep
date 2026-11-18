//! Pickers (modal popups): choose one item, or tick several.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Padding;
use ratatui::{DefaultTerminal, Frame};

use super::popup::popup_frame;
use super::text::fit;
use super::theme::{ACCENT, DIM, GREEN, SELECTED_BG, cursor_mark, fg, rgb};
use super::{is_cancel, read_key};
use crate::error::Result;
use crate::model::IdSet;

const WIDTH: u16 = 56;

/// One line of a picker.
#[derive(Debug, Clone, Default)]
pub struct PickerItem {
    pub label: String,
    /// Drawn before the label (category icon).
    pub icon: Option<String>,
    /// Value returned / ticked when chosen.
    pub id: i64,
    /// Group title: shown in bold, cannot be chosen.
    pub header: bool,
    /// Draw the label in this 0xRRGGBB colour (platforms).
    pub color: Option<u32>,
}

/// Choose one item: j/k or arrows move, Enter chooses, Esc cancels. The
/// cursor starts on item `initial`. Returns the chosen index.
pub fn single(
    terminal: &mut DefaultTerminal,
    background: impl FnMut(&mut Frame),
    title: &str,
    items: &[PickerItem],
    initial: usize,
) -> Result<Option<usize>> {
    let mut picker = Picker::new(title, items, initial, None);
    let accepted = picker.run(terminal, background)?;
    Ok(accepted.then_some(picker.cursor))
}

/// Tick several items: space ticks / unticks, Enter accepts, Esc cancels.
/// `checked` holds the ids ticked at the start. Returns the ticked ids if
/// accepted; on Esc `None` (the caller keeps what it had).
pub fn multi(
    terminal: &mut DefaultTerminal,
    background: impl FnMut(&mut Frame),
    title: &str,
    items: &[PickerItem],
    checked: &IdSet,
) -> Result<Option<IdSet>> {
    // Tick on a copy: Esc must leave `checked` untouched.
    let mut picker = Picker::new(title, items, 0, Some(checked.clone()));
    let accepted = picker.run(terminal, background)?;
    Ok(if accepted { picker.ticks } else { None })
}

/// What a key did to the picker.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Stay,
    Accept,
    Cancel,
}

struct Picker<'a> {
    title: &'a str,
    items: &'a [PickerItem],
    cursor: usize,
    /// First visible item.
    top: usize,
    /// Rows shown in the last frame (depends on the screen height).
    rows: usize,
    /// Multi mode: the working copy of the ticked ids. `None`: single mode.
    ticks: Option<IdSet>,
}

impl<'a> Picker<'a> {
    fn new(title: &'a str, items: &'a [PickerItem], initial: usize, ticks: Option<IdSet>) -> Self {
        let mut picker = Picker {
            title,
            items,
            cursor: initial.min(items.len().saturating_sub(1)),
            top: 0,
            rows: items.len(),
            ticks,
        };
        picker.move_cursor(0); // land on a selectable item
        picker
    }

    /// The shared key loop. Returns true if accepted.
    fn run(
        &mut self,
        terminal: &mut DefaultTerminal,
        mut background: impl FnMut(&mut Frame),
    ) -> Result<bool> {
        if self.items.is_empty() {
            return Ok(false);
        }
        loop {
            terminal.draw(|frame| {
                background(frame);
                self.draw(frame);
            })?;
            let Some(key) = read_key()? else { continue };
            match self.handle_key(key) {
                Outcome::Stay => {}
                Outcome::Accept => return Ok(true),
                Outcome::Cancel => return Ok(false),
            }
        }
    }

    fn handle_key(&mut self, key: KeyEvent) -> Outcome {
        if is_cancel(key) {
            return Outcome::Cancel;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Outcome::Stay;
        }
        let page = self.rows.saturating_sub(1).max(1) as isize;
        let all = self.items.len() as isize;
        match key.code {
            KeyCode::Char('q') => return Outcome::Cancel,
            KeyCode::Enter => return Outcome::Accept,
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor(-1),
            KeyCode::PageDown => self.move_cursor(page),
            KeyCode::PageUp => self.move_cursor(-page),
            KeyCode::Char('g') | KeyCode::Home => self.move_cursor(-all),
            KeyCode::Char('G') | KeyCode::End => self.move_cursor(all),
            KeyCode::Char(' ') => {
                let id = self.items[self.cursor].id;
                if let Some(ticks) = &mut self.ticks
                    && !ticks.remove(id)
                {
                    ticks.insert(id);
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    /// Move the cursor by `delta`, skipping headers (they cannot be chosen):
    /// to the nearest selectable item in the direction of the move, else
    /// the other way.
    fn move_cursor(&mut self, delta: isize) {
        let Some(last) = self.items.len().checked_sub(1) else {
            return;
        };
        let target = self.cursor.saturating_add_signed(delta).min(last);
        let forward = delta >= 0;
        if let Some(i) = self
            .selectable_from(target, forward)
            .or_else(|| self.selectable_from(target, !forward))
        {
            self.cursor = i;
        }
    }

    /// First item that is not a header, from `from` going forward or back.
    fn selectable_from(&self, from: usize, forward: bool) -> Option<usize> {
        let not_header = |&i: &usize| !self.items[i].header;
        if forward {
            (from..self.items.len()).find(not_header)
        } else {
            (0..=from).rev().find(not_header)
        }
    }

    /// Keep the cursor inside the `rows` visible rows.
    fn scroll(&mut self, rows: usize) {
        self.rows = rows;
        if self.cursor < self.top {
            self.top = self.cursor;
        }
        // Show the group header above the first item when scrolling up.
        if self.top > 0 && self.cursor == self.top && self.items[self.top - 1].header {
            self.top -= 1;
        }
        if self.cursor >= self.top + rows {
            self.top = self.cursor + 1 - rows;
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        let max_rows = usize::from(frame.area().height.saturating_sub(8)).max(1);
        let rows = self.items.len().min(max_rows);
        self.scroll(rows);

        let inner = popup_frame(
            frame,
            rows as u16 + 4,
            WIDTH,
            ACCENT,
            self.title,
            Padding::horizontal(1),
        );
        let cols = usize::from(inner.width);

        for (r, i) in (self.top..self.items.len()).take(rows).enumerate() {
            let row = Rect {
                y: inner.y + r as u16,
                height: 1,
                ..inner
            };
            frame.render_widget(self.item_line(i, cols), row);
        }

        let hint = if self.ticks.is_some() {
            "space tick   enter accept   esc cancel"
        } else {
            "enter choose   esc cancel"
        };
        let hint_row = Rect {
            x: inner.x + 1,
            y: inner.bottom().saturating_sub(1),
            height: 1,
            ..inner
        };
        frame.render_widget(Line::styled(hint, fg(DIM)), hint_row);
    }

    /// Item `i` as one line `cols` wide: " [x] icon label".
    fn item_line(&self, i: usize, cols: usize) -> Line<'static> {
        let item = &self.items[i];
        let mut spans = vec![Span::styled(cursor_mark(i == self.cursor), fg(ACCENT))];
        let mut used = 1;
        if let (Some(ticks), false) = (&self.ticks, item.header) {
            let (mark, color) = if ticks.contains(item.id) {
                ("[x]", GREEN)
            } else {
                ("[ ]", DIM)
            };
            spans.push(Span::raw("  "));
            spans.push(Span::styled(mark, fg(color)));
            spans.push(Span::raw(" "));
            used += 6;
        }
        if let Some(icon) = &item.icon {
            spans.push(Span::styled(fit(icon, 3), fg(ACCENT)));
            used += 3;
        }
        let style = if item.header {
            fg(ACCENT).add_modifier(Modifier::BOLD)
        } else {
            item.color.map(|c| fg(rgb(c))).unwrap_or_default()
        };
        spans.push(Span::styled(
            fit(&item.label, cols.saturating_sub(used + 1)),
            style,
        ));

        let line_style = if i == self.cursor {
            Style::new().bg(SELECTED_BG)
        } else {
            Style::new()
        };
        Line::from(spans).style(line_style)
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    fn item(label: &str, id: i64) -> PickerItem {
        PickerItem {
            label: label.into(),
            id,
            ..Default::default()
        }
    }

    fn header(label: &str) -> PickerItem {
        PickerItem {
            header: true,
            ..item(label, 0)
        }
    }

    /// Two groups: [Graphs] DFS BFS [Math] GCD
    fn grouped() -> Vec<PickerItem> {
        vec![
            header("Graphs"),
            item("DFS", 10),
            item("BFS", 11),
            header("Math"),
            item("GCD", 20),
        ]
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::from(code)
    }

    #[test]
    fn cursor_skips_headers() {
        let items = grouped();
        let mut p = Picker::new("t", &items, 0, None);
        assert_eq!(p.cursor, 1, "starts on the first selectable item");

        p.handle_key(key(KeyCode::Char('j')));
        assert_eq!(p.cursor, 2);
        p.handle_key(key(KeyCode::Char('j'))); // over the "Math" header
        assert_eq!(p.cursor, 4);
        p.handle_key(key(KeyCode::Char('j'))); // already last
        assert_eq!(p.cursor, 4);
        p.handle_key(key(KeyCode::Up));
        assert_eq!(p.cursor, 2);
        p.handle_key(key(KeyCode::Char('g'))); // to the top: header 0 -> item 1
        assert_eq!(p.cursor, 1);
        p.handle_key(key(KeyCode::End));
        assert_eq!(p.cursor, 4);
    }

    #[test]
    fn keys_accept_and_cancel() {
        let items = grouped();
        let mut p = Picker::new("t", &items, 0, None);
        assert_eq!(p.handle_key(key(KeyCode::Enter)), Outcome::Accept);
        assert_eq!(p.handle_key(key(KeyCode::Esc)), Outcome::Cancel);
        assert_eq!(p.handle_key(key(KeyCode::Char('q'))), Outcome::Cancel);
        let ctrl_q = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
        assert_eq!(p.handle_key(ctrl_q), Outcome::Stay);
    }

    #[test]
    fn space_ticks_only_in_multi_mode() {
        let items = grouped();
        let start: IdSet = [20].into_iter().collect();
        let mut p = Picker::new("t", &items, 0, Some(start.clone()));
        p.handle_key(key(KeyCode::Char(' '))); // tick DFS
        p.handle_key(key(KeyCode::End));
        p.handle_key(key(KeyCode::Char(' '))); // untick GCD
        let ticks: Vec<i64> = p.ticks.as_ref().unwrap().iter().collect();
        assert_eq!(ticks, [10]);
        assert_eq!(start.len(), 1, "the caller's set is untouched");

        let mut single = Picker::new("t", &items, 0, None);
        single.handle_key(key(KeyCode::Char(' ')));
        assert!(single.ticks.is_none());
    }

    #[test]
    fn scroll_shows_the_header_above() {
        let items = grouped();
        let mut p = Picker::new("t", &items, 4, None);
        p.scroll(2); // 2 rows: cursor on the last item
        assert_eq!((p.top, p.cursor), (3, 4)); // "Math" header + GCD

        p.handle_key(key(KeyCode::Char('k'))); // up to BFS
        p.scroll(2);
        assert_eq!((p.top, p.cursor), (2, 2));
        p.handle_key(key(KeyCode::Char('k'))); // up to DFS: header comes too
        p.scroll(2);
        assert_eq!((p.top, p.cursor), (0, 1));
    }

    #[test]
    fn initial_is_clamped_and_empty_is_fine() {
        let items = grouped();
        assert_eq!(Picker::new("t", &items, 99, None).cursor, 4);
        assert_eq!(Picker::new("t", &[], 0, None).cursor, 0);
    }

    #[test]
    fn draws_ticks_icons_and_hint() {
        let mut items = grouped();
        items[0].icon = Some("*".into());
        let ticks: IdSet = [11].into_iter().collect();
        let mut p = Picker::new("Topics", &items, 0, Some(ticks));

        let mut terminal = Terminal::new(TestBackend::new(80, 20)).unwrap();
        terminal.draw(|f| p.draw(f)).unwrap();
        let buf = terminal.backend().buffer();
        let screen: Vec<String> = (0..20)
            .map(|y| (0..80).map(|x| buf[(x, y)].symbol()).collect())
            .collect();
        println!("{}", screen.join("\n"));

        let text = screen.join("\n");
        assert!(text.contains("╭─ Topics "));
        assert!(text.contains("│  *  Graphs"));
        assert!(text.contains("│ ▸  [ ] DFS"), "the cursor row");
        assert!(text.contains("│    [x] BFS"));
        assert!(text.contains("space tick   enter accept   esc cancel"));
    }
}
