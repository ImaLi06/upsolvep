//! The filter popup: status, a checkbox tree of categories / topics, and
//! the saved filters (activate, save as, delete).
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
use crate::ui::render::text::fit;
use crate::ui::theme::{
    ACCENT, DIM, GREEN, RED, SELECTED_BG, bold, cursor_mark, fg, message_style,
};
use crate::ui::views::popup;
use crate::ui::views::problems_view::{ProblemsView, status_name};
use crate::ui::widgets::frame::{hints, popup_frame};
use crate::ui::{is_cancel, read_key};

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
    /// Cursor and first visible row in the left column.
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
}

impl FilterView {
    fn new(app: &App) -> Self {
        let mut rows = Vec::new();
        for cat in &app.categories {
            rows.push(Row::Category(cat.id));
            rows.extend(
                app.topics
                    .iter()
                    .filter(|t| t.category_id == cat.id)
                    .map(|t| Row::Topic(t.id)),
            );
        }
        let mut fv = FilterView {
            work: Selection::default(),
            rows,
            row: 0,
            row_top: 0,
            list_rows: 1,
            saved: 0,
            right: false,
            close_failed: false,
        };
        fv.reset_work(app);
        fv
    }

    /// Start editing a fresh copy of the active filter. Normalized, so the
    /// tree shows it right even if the stored copy is not in canonical form.
    fn reset_work(&mut self, app: &App) {
        self.work = app.filter.selection.clone();
        self.work.normalize(&app.topics);
    }

    /// Entries of the right column: Default + every saved filter.
    fn saved_count(app: &App) -> usize {
        1 + app.saved_filters.len()
    }

    /// Filter id of entry `i` of the right column.
    fn saved_id(app: &App, i: usize) -> Id<Filter> {
        match i {
            0 => app.default_filter_id,
            _ => app.saved_filters[i - 1].id,
        }
    }

    fn saved_name<'a>(&self, app: &'a App, i: usize) -> &'a str {
        match i {
            0 => "Default",
            _ => &app.saved_filters[i - 1].name,
        }
    }

    /* ---- Keys ------------------------------------------------------ */

    fn handle_key(&mut self, app: &mut App, message: &mut Message, key: KeyEvent) -> Step {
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
            (&mut self.row, self.rows.len())
        };
        if let Some(last) = len.checked_sub(1) {
            *cursor = cursor.saturating_add_signed(delta).min(last);
        }
    }

    fn toggle_row(&mut self, app: &App) {
        match self.rows.get(self.row) {
            Some(&Row::Category(id)) => self.work.toggle_category(&app.topics, id),
            Some(&Row::Topic(id)) => {
                if let Some(t) = find(&app.topics, id) {
                    self.work.toggle_topic(&app.topics, t);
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
        let was_active = id == app.filter.id;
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
        let screen = frame.area();
        if screen.width < 80 || screen.height < 14 {
            return; // the main screen already says "too small"
        }
        let w = (screen.width - 6).min(84);
        let h = screen.height - 4;
        let title = format!("Filter: {}", app.filter.name);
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
            20,
            Line::from(vec![
                Span::styled("Status  ", fg(DIM)),
                Span::styled(
                    format!("‹ {} ›", status_name(self.work.status)),
                    bold(ACCENT),
                ),
            ]),
        );

        // Column titles and the divider between the columns.
        put(
            frame,
            x + 3,
            list_y - 1,
            20,
            Line::styled("Topics", bold(DIM)),
        );
        put(
            frame,
            x + left_w + 3,
            list_y - 1,
            20,
            Line::styled("Saved filters", bold(DIM)),
        );
        for r in list_y - 1..list_y + list_rows {
            put(frame, x + left_w, r, 1, Line::styled("│", fg(DIM)));
        }

        self.draw_topics(frame, app, x + 2, list_y, left_w - 3);
        self.draw_saved(frame, app, x + left_w + 2, list_y, w - left_w - 4);

        let hint_y = y + h - 2;
        let esc = if self.close_failed {
            ("esc", "discard", RED)
        } else {
            ("esc", "close", ACCENT)
        };
        let keys = if self.right {
            hints(&[
                ("enter", "activate", ACCENT),
                ("n", "save as", ACCENT),
                ("x", "delete", ACCENT),
                ("tab", "topics", ACCENT),
                esc,
            ])
        } else {
            hints(&[
                ("space", "tick", ACCENT),
                ("s", "status", ACCENT),
                ("tab", "saved", ACCENT),
                ("n", "save as", ACCENT),
                esc,
            ])
        };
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

        let cols = usize::from(w);
        for (r, i) in (self.row_top..self.rows.len()).take(rows).enumerate() {
            let line = match self.rows[i] {
                Row::Category(id) => {
                    let tick = self.work.category_tick(&app.topics, id);
                    let (mark, color) = match tick {
                        CategoryTick::Full => ("[x]", GREEN),
                        CategoryTick::Partial => ("[-]", GREEN),
                        CategoryTick::Empty => ("[ ]", DIM),
                    };
                    let cat = find(&app.categories, id);
                    let icon = cat.and_then(|c| c.icon.as_deref()).unwrap_or("");
                    let name = cat.map_or("?", |c| c.name.as_str());
                    Line::from(vec![
                        Span::raw(" "),
                        Span::styled(mark, bold(color)),
                        Span::raw(" "),
                        Span::styled(fit(icon, 3), fg(ACCENT)),
                        Span::styled(
                            fit(name, cols.saturating_sub(10)),
                            Style::new().add_modifier(Modifier::BOLD),
                        ),
                    ])
                }
                Row::Topic(id) => {
                    let t = find(&app.topics, id);
                    let on = t.is_some_and(|t| self.work.topic_ticked(t));
                    let (mark, color) = if on { ("[x]", GREEN) } else { ("[ ]", DIM) };
                    let name = t.map_or("?", |t| t.name.as_str());
                    Line::from(vec![
                        Span::raw("     "),
                        Span::styled(mark, fg(color)),
                        Span::raw(" "),
                        Span::raw(fit(name, cols.saturating_sub(11))),
                    ])
                }
            };
            let selected = !self.right && i == self.row;
            put(frame, x, y + r as u16, w, row_line(selected, line));
        }
    }

    /// Default + the saved filters, `w` columns wide from (x, y). The
    /// active one is marked with "●".
    fn draw_saved(&self, frame: &mut Frame, app: &App, x: u16, y: u16, w: u16) {
        let cols = usize::from(w);
        for i in 0..Self::saved_count(app).min(self.list_rows) {
            let active = Self::saved_id(app, i) == app.filter.id;
            let name_style = if active {
                Style::new().add_modifier(Modifier::BOLD)
            } else {
                Style::new()
            };
            let line = Line::from(vec![
                Span::raw(" "),
                Span::styled(if active { "●" } else { " " }, bold(GREEN)),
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
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::db;
    use crate::model::FilterStatus;
    use crate::ui::message::Kind;

    fn app() -> App {
        App::new(db::open_in_memory().unwrap()).unwrap()
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::from(code)
    }

    #[test]
    fn rows_are_categories_followed_by_their_topics() {
        let app = app();
        let fv = FilterView::new(&app);
        assert_eq!(fv.rows.len(), app.categories.len() + app.topics.len());
        let Row::Category(first) = fv.rows[0] else {
            panic!("starts with a category")
        };
        let Row::Topic(t) = fv.rows[1] else {
            panic!("then its topics")
        };
        assert_eq!(find(&app.topics, t).unwrap().category_id, first);
    }

    #[test]
    fn edits_stay_on_the_copy_until_close() {
        let mut message = Message::default();
        let mut app = app();
        let mut fv = FilterView::new(&app);
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char(' '))); // tick the first category
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char('s'))); // status: unsolved
        let Row::Category(cat) = fv.rows[0] else {
            unreachable!()
        };
        assert_eq!(fv.work.category_tick(&app.topics, cat), CategoryTick::Full);
        assert_eq!(fv.work.status, FilterStatus::Unsolved);
        assert!(
            !app.filter.selection.has_ticks(),
            "the active filter is untouched"
        );

        assert_eq!(
            fv.handle_key(&mut app, &mut message, key(KeyCode::Esc)),
            Step::Close
        );
        assert!(fv.close(&mut app, &mut message), "stored: it closes"); // what `run` does
        assert!(app.filter.selection.category_ids.contains(cat));
        assert_eq!(app.filter.selection.status, FilterStatus::Unsolved);
        assert!(message.is_empty());
    }

    /// A popup whose edits are rejected on write (a topic that does not
    /// exist), after one Esc: still open.
    fn failed_close() -> (App, Message, FilterView) {
        let mut message = Message::default();
        let mut app = app();
        let mut fv = FilterView::new(&app);
        fv.work.topic_ids.insert(db::testing::unknown());
        assert_eq!(
            fv.handle_key(&mut app, &mut message, key(KeyCode::Esc)),
            Step::Close
        );
        assert!(!fv.close(&mut app, &mut message), "stays open");
        (app, message, fv)
    }

    #[test]
    fn close_that_cannot_store_keeps_the_popup_and_the_edits() {
        let (app, message, mut fv) = failed_close();
        assert!(fv.work.topic_ids.contains(db::testing::unknown()));
        assert!(!app.filter.selection.has_ticks(), "nothing stored");
        assert_eq!(
            message.text(),
            "Cannot save the filter: the filter refers to something that no longer exists"
        );
        assert_eq!(message.kind(), Some(Kind::Error));
        let screen = render(&mut fv, &app, &message);
        assert!(screen.contains("esc discard"), "{screen}");
    }

    #[test]
    fn any_close_key_again_after_a_failed_close_discards() {
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        for close in [
            key(KeyCode::Esc),
            key(KeyCode::Char('q')),
            key(KeyCode::Char('f')),
            ctrl_c,
        ] {
            let (mut app, mut message, mut fv) = failed_close();
            message.clear(); // what `run` does on every key
            assert_eq!(
                fv.handle_key(&mut app, &mut message, close),
                Step::Close,
                "{close:?}"
            );
            assert!(fv.close(&mut app, &mut message), "closes on {close:?}");
            assert!(!app.filter.selection.has_ticks(), "nothing stored");
            assert_eq!(message.text(), "The filter changes were discarded");
            assert_eq!(message.kind(), Some(Kind::Info));
        }
    }

    #[test]
    fn close_keys_need_no_ctrl_or_alt() {
        let mut message = Message::default();
        let mut app = app();
        let mut fv = FilterView::new(&app);
        let with = |c, m| KeyEvent::new(KeyCode::Char(c), m);
        for c in ['q', 'f'] {
            assert_eq!(
                fv.handle_key(&mut app, &mut message, key(KeyCode::Char(c))),
                Step::Close
            );
            for m in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
                assert_eq!(
                    fv.handle_key(&mut app, &mut message, with(c, m)),
                    Step::Stay,
                    "{m:?}-{c}"
                );
            }
        }
        let ctrl_c = with('c', KeyModifiers::CONTROL);
        assert_eq!(fv.handle_key(&mut app, &mut message, ctrl_c), Step::Close);
    }

    #[test]
    fn ctrl_key_after_a_failed_close_tries_again() {
        let (mut app, mut message, mut fv) = failed_close();
        let ctrl_q = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
        assert_eq!(fv.handle_key(&mut app, &mut message, ctrl_q), Step::Stay);
        assert!(!fv.close_failed);
    }

    #[test]
    fn another_key_after_a_failed_close_tries_again() {
        let (mut app, mut message, mut fv) = failed_close();
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char('j')));
        assert!(render(&mut fv, &app, &message).contains("esc close"));
        message.clear();
        assert!(
            !fv.close(&mut app, &mut message),
            "tried to store again, and failed"
        );
        assert!(message.text().starts_with("Cannot save the filter"));
    }

    #[test]
    fn cursor_moves_in_the_focused_column() {
        let mut message = Message::default();
        let mut app = app();
        let mut fv = FilterView::new(&app);
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char('G')));
        assert_eq!(fv.row, fv.rows.len() - 1);
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char('g')));
        assert_eq!(fv.row, 0);

        fv.handle_key(&mut app, &mut message, key(KeyCode::Tab)); // to the saved filters
        assert!(fv.right);
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char('j'))); // only Default: stays
        assert_eq!((fv.row, fv.saved), (0, 0));
        // Space does nothing on the right.
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char(' ')));
        assert!(!fv.work.has_ticks());
    }

    #[test]
    fn activate_stores_edits_then_switches() {
        let mut message = Message::default();
        let mut app = app();
        let solved = Selection {
            status: FilterStatus::Solved,
            ..Selection::default()
        };
        app.save_filter_as(&solved, "Done").unwrap().fresh();
        let mut fv = FilterView::new(&app);
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char(' '))); // edit the default

        fv.handle_key(&mut app, &mut message, key(KeyCode::Char('l')));
        fv.handle_key(&mut app, &mut message, key(KeyCode::Down)); // "Done"
        fv.handle_key(&mut app, &mut message, key(KeyCode::Enter));

        assert_eq!(app.filter.name, "Done");
        assert_eq!(fv.work.status, FilterStatus::Solved, "now editing Done");
        // Back to the default: it kept the edits made before switching.
        app.activate_filter(app.default_filter_id).unwrap();
        assert!(app.filter.selection.has_ticks());
    }

    /// A saved filter listed in the app but not stored (deleted behind its
    /// back), and a popup with the cursor on it in the right column.
    fn app_with_missing_filter() -> (App, FilterView) {
        let mut message = Message::default();
        let mut app = app();
        app.saved_filters.push(Filter {
            id: db::testing::unknown(),
            name: "Gone".into(),
            is_default: false,
            selection: Selection::default(),
        });
        let mut fv = FilterView::new(&app);
        fv.handle_key(&mut app, &mut message, key(KeyCode::Tab));
        fv.handle_key(&mut app, &mut message, key(KeyCode::Down));
        (app, fv)
    }

    #[test]
    fn activate_keeps_edits_that_cannot_be_stored() {
        let mut message = Message::default();
        let mut app = app();
        app.save_filter_as(&Selection::default(), "Mine")
            .unwrap()
            .fresh();
        let mut fv = FilterView::new(&app);
        fv.work.topic_ids.insert(db::testing::unknown()); // rejected on write
        let edited = fv.work.clone();
        fv.handle_key(&mut app, &mut message, key(KeyCode::Tab));
        fv.handle_key(&mut app, &mut message, key(KeyCode::Down)); // "Mine"
        fv.handle_key(&mut app, &mut message, key(KeyCode::Enter));

        assert!(app.filter.is_default, "still on the default");
        assert_eq!(fv.work, edited, "the edits are kept");
        assert_eq!(
            message.text(),
            "Cannot save the filter: the filter refers to something that no longer exists"
        );
    }

    #[test]
    fn activate_of_a_missing_filter_keeps_the_copy() {
        let mut message = Message::default();
        let (mut app, mut fv) = app_with_missing_filter();
        fv.work.status = FilterStatus::Solved; // stored on the default first
        fv.handle_key(&mut app, &mut message, key(KeyCode::Enter));
        assert!(app.filter.is_default);
        assert_eq!(fv.work.status, FilterStatus::Solved);
        assert_eq!(
            message.text(),
            "Cannot load the filter: the filter no longer exists"
        );
    }

    #[test]
    fn delete_of_a_missing_filter_says_so() {
        let mut message = Message::default();
        let (mut app, mut fv) = app_with_missing_filter();
        fv.delete_selected(&mut app, &mut message); // what `run` does after "y"
        assert_eq!(fv.saved, 1, "the cursor stays");
        assert_eq!(
            message.text(),
            "Cannot delete the filter: the filter no longer exists"
        );
    }

    #[test]
    fn delete_of_the_active_filter_that_cannot_switch_keeps_everything() {
        let mut message = Message::default();
        let mut app = app();
        app.save_filter_as(&Selection::default(), "Mine")
            .unwrap()
            .fresh();
        let mut fv = FilterView::new(&app);
        fv.handle_key(&mut app, &mut message, key(KeyCode::Tab));
        fv.handle_key(&mut app, &mut message, key(KeyCode::Down));
        fv.handle_key(&mut app, &mut message, key(KeyCode::Enter)); // activate "Mine"
        fv.work.status = FilterStatus::Solved; // an edit not stored yet
        app.default_filter_id = db::testing::unknown(); // the default cannot load

        fv.delete_selected(&mut app, &mut message); // what `run` does after "y"
        assert_eq!(app.filter.name, "Mine", "still active");
        assert_eq!(fv.saved, 1, "the cursor stays");
        assert_eq!(fv.work.status, FilterStatus::Solved, "the edit is kept");
        assert!(message.text().starts_with("Cannot delete the filter: "));
    }

    #[test]
    fn x_deletes_saved_filters_but_never_the_default() {
        let mut message = Message::default();
        let mut app = app();
        app.save_filter_as(&Selection::default(), "Tmp")
            .unwrap()
            .fresh();
        let mut fv = FilterView::new(&app);
        fv.handle_key(&mut app, &mut message, key(KeyCode::Tab));

        assert_eq!(
            fv.handle_key(&mut app, &mut message, key(KeyCode::Char('x'))),
            Step::Stay
        );
        assert_eq!(message.text(), "The default filter cannot be deleted");
        assert_eq!(message.kind(), Some(Kind::Error));

        fv.handle_key(&mut app, &mut message, key(KeyCode::Char('j')));
        fv.handle_key(&mut app, &mut message, key(KeyCode::Enter)); // activate "Tmp"
        assert_eq!(
            fv.handle_key(&mut app, &mut message, key(KeyCode::Char('x'))),
            Step::ConfirmDelete
        );
        fv.delete_selected(&mut app, &mut message); // what `run` does after "y"
        assert!(app.saved_filters.is_empty());
        assert_eq!(app.filter.id, app.default_filter_id, "back to the default");
        assert_eq!(fv.saved, 0);
    }

    /// Text of a 90x24 screen with the popup drawn on it.
    fn render(fv: &mut FilterView, app: &App, message: &Message) -> String {
        let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
        terminal.draw(|f| fv.draw(f, app, message)).unwrap();
        let buf = terminal.backend().buffer();
        let screen: Vec<String> = (0..24)
            .map(|y| (0..90).map(|x| buf[(x, y)].symbol()).collect())
            .collect();
        println!("{}", screen.join("\n"));
        screen.join("\n")
    }

    #[test]
    fn draws_status_tree_and_saved_filters() {
        let message = Message::default();
        let app = app();
        let mut fv = FilterView::new(&app);
        fv.work.toggle_topic(&app.topics, &app.topics[0]); // category becomes [-]

        let text = render(&mut fv, &app, &message);

        assert!(text.contains("╭─ Filter: Default "));
        assert!(text.contains("Status  ‹ all ›"));
        assert!(text.contains("Topics") && text.contains("│  Saved filters"));
        // The cursor starts on the first category.
        assert!(text.contains("│ ▸ [-] "), "a partly ticked category");
        assert!(text.contains("│       [x] "), "the ticked topic");
        assert!(text.contains("│   ● Default"), "the active filter");
        assert!(text.contains("space tick   s status   tab saved"));
    }
}
