//! The filter popup: status, a checkbox tree of categories / topics, and
//! the saved filters (activate, save as, delete). `/` searches the tree:
//! only the topics whose name contains the typed text are shown, with
//! their category; a category whose name contains it shows all its topics.
//!
//! It edits a copy of the active filter and stores it when it closes. If
//! that fails it stays open with the edits; closing again discards them.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Padding;
use ratatui::{DefaultTerminal, Frame};

use crate::app::App;
use crate::error::Result;
use crate::model::{Category, CategoryTick, Filter, Id, Selection, Topic, find};
use crate::ui::message::{self, Action, Message};
use crate::ui::render::text::{fit, width};
use crate::ui::theme::{
    ACCENT, ACTIVE_MARK, CHECKED, CURSOR, DIM, GREEN, ICON_COLS, PARTIAL, RED, RULE_V, SELECTED_BG,
    UNCHECKED, bold, cursor_mark, fg, message_style,
};
use crate::ui::views::popup;
use crate::ui::views::problems_view::{ProblemsView, status_name};
use crate::ui::widgets::frame::{draw_too_small, fit_hints, popup_frame};
use crate::ui::widgets::text_input::TextInput;
use crate::ui::{POPUP_MIN, is_cancel, is_ctrl_c, read_key};

/// Widest the filter popup gets; on smaller screens it leaves a margin.
const MAX_COLS: u16 = 84;
/// Width of a heading: the status line and the "Saved filters" title.
const HEADING_COLS: u16 = 20;

/// One line of the left column: a category or one of its topics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    Category(Id<Category>),
    Topic(Id<Topic>),
}

/// What a key asks for.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Stay,
    Close,
    /// Ask for a name and save the edited filter under it.
    SaveAs,
    /// Ask before deleting the selected saved filter.
    ConfirmDelete,
}

/// Run the popup over the main screen until Esc, then store the edits. If
/// they cannot be stored it stays open; Esc again discards them.
pub fn run(
    terminal: &mut DefaultTerminal,
    view: &mut ProblemsView,
    app: &mut App,
    message: &mut Message,
) -> Result<()> {
    let mut fv = FilterView::new(app);
    loop {
        terminal.draw(|f| {
            view.draw(f, app, message);
            fv.draw(f, app, message);
        })?;
        let Some(key) = read_key()? else { continue };
        message.clear();
        match fv.handle_key(app, message, key) {
            Step::Stay => {}
            Step::Close => {
                if fv.close(app, message) {
                    break;
                }
            }
            Step::SaveAs => {
                let background = |f: &mut Frame| {
                    view.draw(f, app, message);
                    fv.draw(f, app, message);
                };
                if let Some(name) = popup::prompt(terminal, background, "Save filter as", "Name")? {
                    let result = app.save_filter_as(&fv.work, &name);
                    if message::report(message, Action::SaveFilter, result).is_some() {
                        message.info(format!("Saved \"{name}\""));
                    }
                }
            }
            Step::ConfirmDelete => {
                let question = format!("Delete the filter \"{}\"?", fv.saved_name(app, fv.saved));
                let background = |f: &mut Frame| {
                    view.draw(f, app, message);
                    fv.draw(f, app, message);
                };
                if popup::confirm(terminal, background, "Delete filter", &question)? {
                    fv.delete_selected(app, message);
                }
            }
        }
    }
    Ok(())
}

struct FilterView {
    /// Edited copy of the active filter's selection.
    work: Selection,
    /// Categories, each followed by its topics.
    rows: Vec<Row>,
    /// Indices in `rows` of the rows shown: all of them, or the ones that
    /// match the search and their categories.
    visible: Vec<usize>,
    /// Cursor and first visible row in the left column, as positions in
    /// `visible`.
    row: usize,
    row_top: usize,
    /// Rows the columns showed in the last frame, for PageUp / PageDown.
    list_rows: usize,
    /// Cursor in the right column: 0 = Default, then the saved filters.
    saved: usize,
    /// Focus: false = topics, true = saved filters.
    right: bool,
    /// The last key tried to close and the edits could not be stored: the
    /// next close discards them instead of trying again.
    close_failed: bool,
    /// Search text for the tree.
    query: TextInput,
    /// Keys go to the search field (after `/`).
    searching: bool,
}

impl FilterView {
    fn new(app: &App) -> Self {
        let mut rows = Vec::new();
        for cat in app.categories() {
            rows.push(Row::Category(cat.id));
            rows.extend(
                app.topics()
                    .iter()
                    .filter(|t| t.category_id == cat.id)
                    .map(|t| Row::Topic(t.id)),
            );
        }
        let mut fv = FilterView {
            work: Selection::default(),
            visible: (0..rows.len()).collect(),
            rows,
            row: 0,
            row_top: 0,
            list_rows: 1,
            saved: 0,
            right: false,
            close_failed: false,
            query: TextInput::default(),
            searching: false,
        };
        fv.reset_work(app);
        fv
    }

    /// Start editing a fresh copy of the active filter. Normalized, so the
    /// tree shows it right even if the stored copy is not in canonical form.
    fn reset_work(&mut self, app: &App) {
        self.work = app.filter().selection.clone();
        self.work.normalize(app.topics());
    }

    /// Entries of the right column: Default + every saved filter.
    fn saved_count(app: &App) -> usize {
        1 + app.saved_filters().len()
    }

    /// Filter id of entry `i` of the right column.
    fn saved_id(app: &App, i: usize) -> Id<Filter> {
        match i {
            0 => app.default_filter_id(),
            _ => app.saved_filters()[i - 1].id,
        }
    }

    fn saved_name<'a>(&self, app: &'a App, i: usize) -> &'a str {
        match i {
            0 => "Default",
            _ => &app.saved_filters()[i - 1].name,
        }
    }

    /* ---- Keys ------------------------------------------------------ */

    fn handle_key(&mut self, app: &mut App, message: &mut Message, key: KeyEvent) -> Step {
        if self.searching && !is_ctrl_c(key) {
            self.close_failed = false;
            self.search_key(app, key);
            return Step::Stay;
        }
        // Esc first clears the search, then closes.
        if key.code == KeyCode::Esc && self.is_filtered() {
            self.close_failed = false;
            self.clear_search(app);
            return Step::Stay;
        }
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        if is_cancel(key) || (plain && matches!(key.code, KeyCode::Char('q' | 'f'))) {
            return Step::Close;
        }
        // Any other key: the next close tries to store the edits again.
        self.close_failed = false;
        if !plain {
            return Step::Stay;
        }
        let page = self.list_rows.saturating_sub(1).max(1) as isize;
        match key.code {
            KeyCode::Tab | KeyCode::Left | KeyCode::Right | KeyCode::Char('h' | 'l') => {
                self.right = !self.right;
            }
            KeyCode::Char('j') | KeyCode::Down => self.move_cursor(app, 1),
            KeyCode::Char('k') | KeyCode::Up => self.move_cursor(app, -1),
            KeyCode::PageDown => self.move_cursor(app, page),
            KeyCode::PageUp => self.move_cursor(app, -page),
            KeyCode::Char('g') | KeyCode::Home => self.move_cursor(app, isize::MIN),
            KeyCode::Char('G') | KeyCode::End => self.move_cursor(app, isize::MAX),
            KeyCode::Char('s') => self.work.status = self.work.status.next(),
            KeyCode::Char('/') if !self.right => self.searching = true,
            KeyCode::Char('n') => return Step::SaveAs,
            KeyCode::Char(' ') if !self.right => self.toggle_row(app),
            KeyCode::Enter if self.right => self.activate_selected(app, message),
            KeyCode::Char('x') if self.right => {
                if self.saved == 0 {
                    message.error("The default filter cannot be deleted".into());
                } else {
                    return Step::ConfirmDelete;
                }
            }
            _ => {}
        }
        Step::Stay
    }

    /// A key while typing the search: Enter ends it, Esc clears it, the
    /// arrows and PageUp / PageDown move; other keys edit the text.
    fn search_key(&mut self, app: &App, key: KeyEvent) {
        let page = self.list_rows.saturating_sub(1).max(1) as isize;
        match key.code {
            KeyCode::Esc => self.clear_search(app),
            KeyCode::Enter => self.searching = false,
            KeyCode::Down => self.move_cursor(app, 1),
            KeyCode::Up => self.move_cursor(app, -1),
            KeyCode::PageDown => self.move_cursor(app, page),
            KeyCode::PageUp => self.move_cursor(app, -page),
            _ => {
                let before = self.query.text();
                if self.query.handle_key(key) && self.query.text() != before {
                    self.refilter(app);
                }
            }
        }
    }

    /// True if the tree shows only the rows that match a search.
    fn is_filtered(&self) -> bool {
        !self.query.text().is_empty()
    }

    fn clear_search(&mut self, app: &App) {
        self.query = TextInput::default();
        self.searching = false;
        self.refilter(app);
    }

    /// Recompute `visible` from the search text. The cursor stays on the
    /// same row if it is still shown, else goes to the first one.
    fn refilter(&mut self, app: &App) {
        let current = self.visible.get(self.row).copied();
        self.visible = matching_rows(&self.rows, app, &self.query.text());
        self.row_top = 0;
        self.row = current
            .and_then(|i| self.visible.iter().position(|&v| v == i))
            .unwrap_or(0);
    }

    /// Store the edits before the popup closes (only writes if something
    /// changed). Returns whether it can close: on error it stays open with
    /// the edits and the message, and closing again right away discards
    /// them.
    fn close(&mut self, app: &mut App, message: &mut Message) -> bool {
        if self.close_failed {
            message.info("The filter changes were discarded".into());
            return true;
        }
        let result = app.apply_filter(&self.work);
        let stored = message::report(message, Action::SaveFilter, result).is_some();
        self.close_failed = !stored;
        stored
    }

    /// Move the cursor of the focused column by `delta`, clamped.
    fn move_cursor(&mut self, app: &App, delta: isize) {
        let (cursor, len) = if self.right {
            (&mut self.saved, Self::saved_count(app))
        } else {
            (&mut self.row, self.visible.len())
        };
        if let Some(last) = len.checked_sub(1) {
            *cursor = cursor.saturating_add_signed(delta).min(last);
        }
    }

    fn toggle_row(&mut self, app: &App) {
        match self.visible.get(self.row).map(|&i| self.rows[i]) {
            Some(Row::Category(id)) => self.work.toggle_category(app.topics(), id),
            Some(Row::Topic(id)) => {
                if let Some(t) = find(app.topics(), id) {
                    self.work.toggle_topic(app.topics(), t);
                }
            }
            None => {}
        }
    }

    fn activate_selected(&mut self, app: &mut App, message: &mut Message) {
        // Edits so far belong to the filter that was active: store them
        // first. If that fails, stay on it so the edits are not lost.
        let applied = app.apply_filter(&self.work);
        if message::report(message, Action::SaveFilter, applied).is_none() {
            return;
        }
        let activated = app.activate_filter(Self::saved_id(app, self.saved));
        if message::report_error(message, Action::LoadFilter, activated).is_some() {
            // Its problems were just loaded: a failed reload while storing
            // the edits no longer shows.
            message.clear();
            self.reset_work(app);
        }
    }

    fn delete_selected(&mut self, app: &mut App, message: &mut Message) {
        let id = Self::saved_id(app, self.saved);
        let was_active = id == app.filter().id;
        let result = app.delete_saved_filter(id);
        if message::report(message, Action::DeleteFilter, result).is_none() {
            return;
        }
        if was_active {
            self.reset_work(app); // the default is active now: edit that one
        }
        self.saved = self.saved.min(Self::saved_count(app) - 1);
    }

    /* ---- Drawing --------------------------------------------------- */

    fn draw(&mut self, frame: &mut Frame, app: &App, message: &Message) {
        if draw_too_small(frame, POPUP_MIN) {
            return;
        }
        let screen = frame.area();
        let w = screen.width.saturating_sub(6).min(MAX_COLS);
        let h = screen.height.saturating_sub(4);
        let title = format!("Filter: {}", app.filter().name);
        let inner = popup_frame(frame, h, w, ACCENT, &title, Padding::ZERO);
        // (x, y) is the popup's corner; everything below is placed from it.
        let (x, y) = (inner.x - 1, inner.y - 1);
        let list_y = y + 5;
        let list_rows = h - 8;
        let left_w = w * 3 / 5;
        self.list_rows = usize::from(list_rows);

        put(
            frame,
            x + 3,
            y + 2,
            HEADING_COLS,
            Line::from(vec![
                Span::styled("Status  ", fg(DIM)),
                Span::styled(
                    format!("‹ {} ›", status_name(self.work.status)),
                    bold(ACCENT),
                ),
            ]),
        );

        // Column titles and the divider between the columns.
        self.draw_topics_heading(frame, x + 3, list_y - 1, left_w - 4);
        put(
            frame,
            x + left_w + 3,
            list_y - 1,
            // Kept inside the column: the line's style fills its whole area,
            // and on a narrow screen 20 columns reach past the border.
            HEADING_COLS.min(w - left_w - 4),
            Line::styled("Saved filters", bold(DIM)),
        );
        for r in list_y - 1..list_y + list_rows {
            put(frame, x + left_w, r, 1, Line::styled(RULE_V, fg(DIM)));
        }

        self.draw_topics(frame, app, x + 2, list_y, left_w - 3);
        self.draw_saved(frame, app, x + left_w + 2, list_y, w - left_w - 4);

        let hint_y = y + h - 2;
        let esc = if self.is_filtered() {
            ("esc", "clear", ACCENT)
        } else if self.close_failed {
            ("esc", "discard", RED)
        } else {
            ("esc", "close", ACCENT)
        };
        let mut keys = if self.searching {
            vec![("enter", "done", ACCENT), ("esc", "clear", ACCENT)]
        } else if self.right {
            vec![
                ("enter", "activate", ACCENT),
                ("n", "save as", ACCENT),
                ("x", "delete", ACCENT),
                ("tab", "topics", ACCENT),
                esc,
            ]
        } else {
            vec![
                ("space", "tick", ACCENT),
                ("/", "search", ACCENT),
                ("s", "status", ACCENT),
                ("tab", "saved", ACCENT),
                ("n", "save as", ACCENT),
                esc,
            ]
        };
        // Filtered after a failed close, Esc clears the search but q, f
        // and Ctrl-C discard. The warning goes first: narrow, the hints
        // between it and esc are dropped before it.
        if self.is_filtered() && self.close_failed {
            keys.insert(0, ("q", "discard", RED));
        }
        // Narrow, the last hints before the way out go first; that one
        // always stays. Below about 80 columns some keys are then not
        // shown (accepted:
        // they still work, and the full row returns on a wider screen).
        let keys = fit_hints(&keys, usize::from(w - 6));
        put(frame, x + 3, hint_y, w - 6, keys);
        if let Some(kind) = message.kind() {
            let msg = fit(message.text(), usize::from(w - 6));
            put(
                frame,
                x + 3,
                hint_y - 1,
                w - 6,
                Line::styled(msg, message_style(kind)),
            );
        }
    }

    /// "Topics", then " / text" while searching or filtered; `w` columns
    /// wide from (x, y).
    fn draw_topics_heading(&mut self, frame: &mut Frame, x: u16, y: u16, w: u16) {
        const TITLE: &str = "Topics";
        put(frame, x, y, w, Line::styled(TITLE, bold(DIM)));
        if !self.searching && !self.is_filtered() {
            return;
        }
        let slash_x = x + width(TITLE) as u16 + 2;
        put(
            frame,
            slash_x,
            y,
            w.saturating_sub(slash_x - x),
            Line::styled("/ ", bold(ACCENT)),
        );
        let field_x = slash_x + 2;
        let field =
            Rect::new(field_x, y, w.saturating_sub(field_x - x), 1).intersection(frame.area());
        self.query
            .render(frame, field, Style::new(), self.searching);
    }

    /// The checkbox tree, `w` columns wide from (x, y).
    fn draw_topics(&mut self, frame: &mut Frame, app: &App, x: u16, y: u16, w: u16) {
        // Keep the cursor inside the visible rows.
        let rows = self.list_rows;
        if self.row < self.row_top {
            self.row_top = self.row;
        }
        if self.row >= self.row_top + rows {
            self.row_top = self.row + 1 - rows;
        }

        if self.visible.is_empty() {
            put(frame, x, y, w, Line::styled("  No matches", fg(DIM)));
        }
        let cols = usize::from(w);
        for (r, pos) in (self.row_top..self.visible.len()).take(rows).enumerate() {
            let line = self.tree_line(app, self.visible[pos], cols);
            let selected = !self.right && pos == self.row;
            put(frame, x, y + r as u16, w, row_line(selected, line));
        }
    }

    /// Row `i` of the category / topic tree; once `row_line` adds the
    /// cursor, it fills `cols` columns but one.
    fn tree_line(&self, app: &App, i: usize, cols: usize) -> Line<'static> {
        match self.rows[i] {
            Row::Category(id) => {
                let tick = self.work.category_tick(app.topics(), id);
                let (mark, color) = match tick {
                    CategoryTick::Full => (CHECKED, GREEN),
                    CategoryTick::Partial => (PARTIAL, GREEN),
                    CategoryTick::Empty => (UNCHECKED, DIM),
                };
                let cat = find(app.categories(), id);
                let icon = cat.and_then(|c| c.icon.as_deref()).unwrap_or("");
                let name = cat.map_or("?", |c| c.name.as_str());
                Line::from(vec![
                    Span::raw(" "),
                    Span::styled(mark, bold(color)),
                    Span::raw(" "),
                    Span::styled(fit(icon, ICON_COLS), fg(ACCENT)),
                    Span::styled(
                        // cursor, space, box, space, icon, then one spare column
                        fit(
                            name,
                            cols.saturating_sub(
                                width(CURSOR) + 1 + width(mark) + 1 + ICON_COLS + 1,
                            ),
                        ),
                        Style::new().add_modifier(Modifier::BOLD),
                    ),
                ])
            }
            Row::Topic(id) => {
                let t = find(app.topics(), id);
                let on = t.is_some_and(|t| self.work.topic_ticked(t));
                let (mark, color) = if on {
                    (CHECKED, GREEN)
                } else {
                    (UNCHECKED, DIM)
                };
                let name = t.map_or("?", |t| t.name.as_str());
                Line::from(vec![
                    Span::raw("     "),
                    Span::styled(mark, fg(color)),
                    Span::raw(" "),
                    // cursor, indent, box, space, then one spare column
                    Span::raw(fit(
                        name,
                        cols.saturating_sub(width(CURSOR) + 5 + width(mark) + 1 + 1),
                    )),
                ])
            }
        }
    }

    /// Default + the saved filters, `w` columns wide from (x, y). The
    /// active one is marked with "●".
    fn draw_saved(&self, frame: &mut Frame, app: &App, x: u16, y: u16, w: u16) {
        let cols = usize::from(w);
        for i in 0..Self::saved_count(app).min(self.list_rows) {
            let active = Self::saved_id(app, i) == app.filter().id;
            let name_style = if active {
                Style::new().add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };
            let line = Line::from(vec![
                Span::raw(" "),
                Span::styled(if active { ACTIVE_MARK } else { " " }, bold(GREEN)),
                Span::raw(" "),
                Span::styled(
                    fit(self.saved_name(app, i), cols.saturating_sub(5)),
                    name_style,
                ),
            ]);
            let selected = self.right && i == self.saved;
            put(frame, x, y + i as u16, w, row_line(selected, line));
        }
    }
}

/// Indices in `rows` of the rows that match `query` (case ignored): each
/// topic whose name contains it, under its category, and every topic of a
/// category whose name contains it. An empty query matches every row.
fn matching_rows(rows: &[Row], app: &App, query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    let contains = |name: &str| name.to_lowercase().contains(&query);
    let mut visible = Vec::new();
    let mut category = None; // the topics' category row, until it is shown
    let mut whole_category = false;
    for (i, row) in rows.iter().enumerate() {
        match *row {
            Row::Category(id) => {
                whole_category = find(app.categories(), id).is_some_and(|c| contains(&c.name));
                category = Some(i);
                if whole_category {
                    visible.extend(category.take());
                }
            }
            Row::Topic(id) => {
                if whole_category || find(app.topics(), id).is_some_and(|t| contains(&t.name)) {
                    visible.extend(category.take());
                    visible.push(i);
                }
            }
        }
    }
    visible
}

/// A row: the cursor mark, then `line`; on the selected-row background
/// if `selected`.
fn row_line(selected: bool, mut line: Line<'static>) -> Line<'static> {
    line.spans
        .insert(0, Span::styled(cursor_mark(selected), fg(ACCENT)));
    if selected {
        line.style(Style::new().bg(SELECTED_BG))
    } else {
        line
    }
}

/// Draw `line` at (x, y), clipped to `width` columns and to the screen.
fn put(frame: &mut Frame, x: u16, y: u16, width: u16, line: Line) {
    let area = Rect::new(x, y, width, 1).intersection(frame.area());
    frame.render_widget(line, area);
}

#[cfg(test)]
mod tests;
