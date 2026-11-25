//! Pickers (modal popups): choose one item, or tick several. `/` searches:
//! only the items whose label contains the typed text are shown (with their
//! group headers).

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Padding;
use ratatui::{DefaultTerminal, Frame};

use crate::error::Result;
use crate::model::{Category, Id, IdSet, Rgb, Topic};
use crate::ui::render::text::{fit, width};
use crate::ui::theme::{
    ACCENT, CHECKED, CURSOR, DIM, GREEN, ICON_COLS, SELECTED_BG, UNCHECKED, bold, cursor_mark, fg,
    rgb,
};
use crate::ui::widgets::frame::popup_frame;
use crate::ui::widgets::text_input::TextInput;
use crate::ui::{is_ctrl_c, read_key};

const WIDTH: u16 = 56;

/// One line of a picker of `T` items.
#[derive(Debug, Clone)]
pub struct PickerItem<T> {
    /// The text shown.
    pub label: String,
    /// Drawn before the label (category icon).
    pub icon: Option<String>,
    /// The item this line stands for, ticked when chosen. `None` for group
    /// headers and for lines that are no item ("— none —", "+ new…").
    pub id: Option<Id<T>>,
    /// Group title: shown in bold, cannot be chosen.
    pub header: bool,
    /// Draw the label in this colour (platforms).
    pub color: Option<Rgb>,
}

/// Written by hand: deriving it would require `T: Default`.
impl<T> Default for PickerItem<T> {
    fn default() -> Self {
        PickerItem {
            label: String::new(),
            icon: None,
            id: None,
            header: false,
            color: None,
        }
    }
}

/// Every topic under a header for its category, for a topics picker.
pub fn topic_items(categories: &[Category], topics: &[Topic]) -> Vec<PickerItem<Topic>> {
    let mut items = Vec::new();
    for cat in categories {
        items.push(PickerItem {
            label: cat.name.clone(),
            icon: cat.icon.clone(),
            header: true,
            ..Default::default()
        });
        items.extend(
            topics
                .iter()
                .filter(|t| t.category_id == cat.id)
                .map(|t| PickerItem {
                    label: t.name.clone(),
                    id: Some(t.id),
                    ..Default::default()
                }),
        );
    }
    items
}

/// Choose one item: j/k or arrows move, Enter chooses, Esc cancels. The
/// cursor starts on item `initial`. Returns the chosen index in `items`.
pub fn single<T>(
    terminal: &mut DefaultTerminal,
    background: impl FnMut(&mut Frame),
    title: &str,
    items: &[PickerItem<T>],
    initial: usize,
) -> Result<Option<usize>> {
    let mut picker = Picker::new(title, items, initial, None);
    let accepted = picker.run(terminal, background)?;
    Ok(if accepted { picker.chosen() } else { None })
}

/// Tick several items: space ticks / unticks, Enter accepts, Esc cancels.
/// `checked` holds the ids ticked at the start. Returns the ticked ids if
/// accepted; on Esc `None` (the caller keeps what it had).
pub fn multi<T>(
    terminal: &mut DefaultTerminal,
    background: impl FnMut(&mut Frame),
    title: &str,
    items: &[PickerItem<T>],
    checked: &IdSet<T>,
) -> Result<Option<IdSet<T>>> {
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

struct Picker<'a, T> {
    title: &'a str,
    items: &'a [PickerItem<T>],
    /// Indices in `items` of the rows shown: all of them, or the ones that
    /// match the search and their group headers.
    visible: Vec<usize>,
    /// Row of `visible` under the cursor.
    cursor: usize,
    /// First visible row.
    top: usize,
    /// Rows shown in the last frame (depends on the screen height).
    rows: usize,
    /// Multi mode: the working copy of the ticked ids. `None`: single mode.
    ticks: Option<IdSet<T>>,
    query: TextInput,
    /// Keys go to the search field (after `/`).
    searching: bool,
}

impl<'a, T> Picker<'a, T> {
    fn new(
        title: &'a str,
        items: &'a [PickerItem<T>],
        initial: usize,
        ticks: Option<IdSet<T>>,
    ) -> Self {
        let mut picker = Picker {
            title,
            items,
            visible: (0..items.len()).collect(),
            cursor: initial.min(items.len().saturating_sub(1)),
            top: 0,
            rows: items.len(),
            ticks,
            query: TextInput::default(),
            searching: false,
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

    /// Index in `items` of the item under the cursor, if one can be chosen
    /// (`None` when the search matches nothing).
    fn chosen(&self) -> Option<usize> {
        self.visible
            .get(self.cursor)
            .copied()
            .filter(|&i| !self.items[i].header)
    }

    fn handle_key(&mut self, key: KeyEvent) -> Outcome {
        if is_ctrl_c(key) {
            return Outcome::Cancel;
        }
        let page = self.rows.saturating_sub(1).max(1) as isize;
        if self.searching {
            match key.code {
                KeyCode::Esc => self.set_query(TextInput::default()),
                KeyCode::Enter => self.searching = false,
                KeyCode::Down => self.move_cursor(1),
                KeyCode::Up => self.move_cursor(-1),
                KeyCode::PageDown => self.move_cursor(page),
                KeyCode::PageUp => self.move_cursor(-page),
                _ => {
                    let before = self.query.text();
                    if self.query.handle_key(key) && self.query.text() != before {
                        self.refilter();
                    }
                }
            }
            return Outcome::Stay;
        }

        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Outcome::Stay;
        }
        let all = self.visible.len() as isize;
        match key.code {
            // Esc first clears the search, then cancels.
            KeyCode::Esc if !self.query.text().is_empty() => self.set_query(TextInput::default()),
            KeyCode::Esc | KeyCode::Char('q') => return Outcome::Cancel,
            KeyCode::Char('/') => self.searching = true,
            KeyCode::Enter if self.ticks.is_some() || self.chosen().is_some() => {
                return Outcome::Accept;
            }
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor(-1),
            KeyCode::PageDown => self.move_cursor(page),
            KeyCode::PageUp => self.move_cursor(-page),
            KeyCode::Char('g') | KeyCode::Home => self.move_cursor(-all),
            KeyCode::Char('G') | KeyCode::End => self.move_cursor(all),
            KeyCode::Char(' ') => {
                let id = self.chosen().and_then(|i| self.items[i].id);
                if let (Some(id), Some(ticks)) = (id, &mut self.ticks)
                    && !ticks.remove(id)
                {
                    ticks.insert(id);
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    fn set_query(&mut self, query: TextInput) {
        self.query = query;
        self.searching = false;
        self.refilter();
    }

    /// Recompute `visible` from the search text. The cursor stays on the
    /// same item if it is still shown, else goes to the first match.
    fn refilter(&mut self) {
        let current = self.chosen();
        let q = self.query.text().to_lowercase();
        self.visible = if q.is_empty() {
            (0..self.items.len()).collect()
        } else {
            let mut visible = Vec::new();
            let mut header = None; // the group's header, until it is shown
            for (i, item) in self.items.iter().enumerate() {
                if item.header {
                    header = Some(i);
                } else if item.label.to_lowercase().contains(&q) {
                    visible.extend(header.take());
                    visible.push(i);
                }
            }
            visible
        };
        self.top = 0;
        self.cursor = current
            .and_then(|i| self.visible.iter().position(|&v| v == i))
            .unwrap_or(0);
        self.move_cursor(0);
    }

    /// Move the cursor by `delta`, skipping headers (they cannot be chosen):
    /// to the nearest selectable row in the direction of the move, else
    /// the other way.
    fn move_cursor(&mut self, delta: isize) {
        let Some(last) = self.visible.len().checked_sub(1) else {
            self.cursor = 0;
            return;
        };
        let target = self.cursor.saturating_add_signed(delta).min(last);
        let forward = delta >= 0;
        if let Some(row) = self
            .selectable_from(target, forward)
            .or_else(|| self.selectable_from(target, !forward))
        {
            self.cursor = row;
        }
    }

    fn is_header(&self, row: usize) -> bool {
        self.items[self.visible[row]].header
    }

    /// First row that is not a header, from `from` going forward or back.
    fn selectable_from(&self, from: usize, forward: bool) -> Option<usize> {
        let not_header = |&row: &usize| !self.is_header(row);
        if forward {
            (from..self.visible.len()).find(not_header)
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
        if self.top > 0 && self.cursor == self.top && self.is_header(self.top - 1) {
            self.top -= 1;
        }
        if self.cursor >= self.top + rows {
            self.top = self.cursor + 1 - rows;
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        // The height follows the full list, so it does not jump while the
        // search narrows it.
        let max_rows = usize::from(frame.area().height.saturating_sub(9)).max(1);
        let rows = self.items.len().min(max_rows);
        self.scroll(rows);

        // Search line, the rows, a blank line and the hints.
        let inner = popup_frame(
            frame,
            rows as u16 + 5,
            WIDTH,
            ACCENT,
            self.title,
            Padding::horizontal(1),
        );
        let cols = usize::from(inner.width);
        let row_area = |r: usize| Rect {
            y: inner.y + r as u16,
            height: 1,
            ..inner
        };

        self.draw_search(frame, row_area(0));
        if self.visible.is_empty() {
            frame.render_widget(Line::styled("  No matches", fg(DIM)), row_area(1));
        }
        for (r, row) in (self.top..self.visible.len()).take(rows).enumerate() {
            frame.render_widget(self.item_line(row, cols), row_area(r + 1));
        }

        let hint = match (self.searching, self.ticks.is_some()) {
            (true, _) => "enter done   esc clear",
            (false, true) => "/ search   space tick   enter accept   esc cancel",
            (false, false) => "/ search   enter choose   esc cancel",
        };
        let hint_row = Rect {
            x: inner.x + 1,
            y: inner.bottom().saturating_sub(1),
            height: 1,
            ..inner
        };
        frame.render_widget(Line::styled(hint, fg(DIM)), hint_row);
    }

    /// " / text" while searching or filtered; empty otherwise.
    fn draw_search(&mut self, frame: &mut Frame, area: Rect) {
        if !self.searching && self.query.text().is_empty() {
            return;
        }
        frame.render_widget(Span::styled(" / ", bold(ACCENT)), area);
        let field = Rect {
            x: area.x + 3,
            width: area.width.saturating_sub(3),
            ..area
        };
        self.query
            .render(frame, field, Style::new(), self.searching);
    }

    /// Row `row` as one line `cols` wide: " [x] icon label".
    fn item_line(&self, row: usize, cols: usize) -> Line<'static> {
        let item = &self.items[self.visible[row]];
        let mut spans = vec![Span::styled(cursor_mark(row == self.cursor), fg(ACCENT))];
        let mut used = width(CURSOR);
        if let (Some(ticks), false) = (&self.ticks, item.header) {
            let (mark, color) = if item.id.is_some_and(|id| ticks.contains(id)) {
                (CHECKED, GREEN)
            } else {
                (UNCHECKED, DIM)
            };
            spans.push(Span::raw("  "));
            spans.push(Span::styled(mark, fg(color)));
            spans.push(Span::raw(" "));
            used += 2 + width(mark) + 1;
        }
        if let Some(icon) = &item.icon {
            spans.push(Span::styled(fit(icon, ICON_COLS), fg(ACCENT)));
            used += ICON_COLS;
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

        let line_style = if row == self.cursor {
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

    fn item(label: &str, id: i64) -> PickerItem<Topic> {
        PickerItem {
            label: label.into(),
            id: Some(Id::new(id)),
            ..Default::default()
        }
    }

    fn header(label: &str) -> PickerItem<Topic> {
        PickerItem {
            label: label.into(),
            header: true,
            ..Default::default()
        }
    }

    /// Ticked ids as raw values, in order.
    fn raw(ticks: Option<&IdSet<Topic>>) -> Vec<i64> {
        ticks.unwrap().iter().map(Id::get).collect()
    }

    /// Two groups: [Graphs] DFS BFS [Math] GCD
    fn grouped() -> Vec<PickerItem<Topic>> {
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
        let start: IdSet<Topic> = [Id::new(20)].into_iter().collect();
        let mut p = Picker::new("t", &items, 0, Some(start.clone()));
        p.handle_key(key(KeyCode::Char(' '))); // tick DFS
        p.handle_key(key(KeyCode::End));
        p.handle_key(key(KeyCode::Char(' '))); // untick GCD
        assert_eq!(raw(p.ticks.as_ref()), [10]);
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
        assert_eq!(Picker::<Topic>::new("t", &[], 0, None).cursor, 0);
    }

    #[test]
    fn draws_ticks_icons_and_hint() {
        let mut items = grouped();
        items[0].icon = Some("*".into());
        let ticks: IdSet<Topic> = [Id::new(11)].into_iter().collect();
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
        assert!(text.contains("/ search   space tick   enter accept   esc cancel"));
    }

    #[test]
    fn long_labels_are_cut_to_the_row_width() {
        let mut items = grouped();
        for it in &mut items {
            it.label = "a label far too long for the row".into();
            it.icon = Some("*".into());
        }
        let ticks: IdSet<Topic> = [Id::new(11)].into_iter().collect();
        let p = Picker::new("Topics", &items, 0, Some(ticks));
        let cols = 20;
        for row in 0..p.visible.len() {
            let line = p.item_line(row, cols);
            // Every row, header or item, fills the row but one spare column.
            assert_eq!(line.width(), cols - 1, "row {row}");
            let text: String = line.spans.iter().map(|s| s.content.as_ref()).collect();
            assert!(text.ends_with('…'), "{text:?}");
        }
    }

    fn type_text(p: &mut Picker<Topic>, text: &str) {
        for c in text.chars() {
            p.handle_key(key(KeyCode::Char(c)));
        }
    }

    fn shown(p: &Picker<Topic>) -> Vec<String> {
        p.visible
            .iter()
            .map(|&i| p.items[i].label.clone())
            .collect()
    }

    #[test]
    fn search_keeps_matches_and_their_headers() {
        let items = grouped();
        let mut p = Picker::new("t", &items, 0, None);
        p.handle_key(key(KeyCode::Char('/')));
        assert!(p.searching);
        type_text(&mut p, "fs"); // DFS and BFS, case ignored
        assert_eq!(shown(&p), ["Graphs", "DFS", "BFS"]);
        assert_eq!(p.chosen(), Some(1), "cursor on the first match");

        // j is typed, not a move, while searching; arrows still move.
        type_text(&mut p, "j");
        assert_eq!(shown(&p), Vec::<String>::new());
        assert_eq!(p.chosen(), None);
        assert_eq!(p.handle_key(key(KeyCode::Enter)), Outcome::Stay); // leaves search
        assert_eq!(
            p.handle_key(key(KeyCode::Enter)),
            Outcome::Stay,
            "nothing to choose"
        );

        p.handle_key(key(KeyCode::Char('/')));
        p.handle_key(key(KeyCode::Backspace));
        p.handle_key(key(KeyCode::Down));
        assert_eq!(p.chosen(), Some(2), "BFS");
        p.handle_key(key(KeyCode::Enter)); // done searching
        assert!(!p.searching);
        assert_eq!(p.handle_key(key(KeyCode::Enter)), Outcome::Accept);
    }

    #[test]
    fn esc_clears_the_search_before_cancelling() {
        let items = grouped();
        let mut p = Picker::new("t", &items, 0, None);
        p.handle_key(key(KeyCode::Char('/')));
        type_text(&mut p, "gcd");
        assert_eq!(shown(&p), ["Math", "GCD"]);

        p.handle_key(key(KeyCode::Enter));
        assert_eq!(p.handle_key(key(KeyCode::Esc)), Outcome::Stay);
        assert_eq!(shown(&p).len(), 5, "all items again");
        assert_eq!(p.chosen(), Some(4), "still on GCD");
        assert_eq!(p.handle_key(key(KeyCode::Esc)), Outcome::Cancel);

        // Ctrl-C cancels at once, even while searching.
        p.handle_key(key(KeyCode::Char('/')));
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(p.handle_key(ctrl_c), Outcome::Cancel);
    }

    #[test]
    fn ticks_survive_the_search() {
        let items = grouped();
        let mut p = Picker::new("t", &items, 0, Some(IdSet::default()));
        p.handle_key(key(KeyCode::Char('/')));
        type_text(&mut p, "gcd");
        p.handle_key(key(KeyCode::Enter));
        p.handle_key(key(KeyCode::Char(' '))); // tick GCD
        p.handle_key(key(KeyCode::Esc)); // clear the search
        p.handle_key(key(KeyCode::Char('g')));
        p.handle_key(key(KeyCode::Char(' '))); // tick DFS
        assert_eq!(raw(p.ticks.as_ref()), [20, 10]);
    }

    #[test]
    fn draws_the_search_line() {
        let items = grouped();
        let mut p = Picker::new("Problems", &items, 0, None);
        p.handle_key(key(KeyCode::Char('/')));
        type_text(&mut p, "zzz");

        let mut terminal = Terminal::new(TestBackend::new(80, 20)).unwrap();
        terminal.draw(|f| p.draw(f)).unwrap();
        let buf = terminal.backend().buffer();
        let text: String = (0..20)
            .map(|y| (0..80).map(|x| buf[(x, y)].symbol()).collect::<String>() + "\n")
            .collect();
        println!("{text}");
        assert!(text.contains("│  / zzz"));
        assert!(text.contains("No matches"));
        assert!(text.contains("enter done   esc clear"));
    }
}
