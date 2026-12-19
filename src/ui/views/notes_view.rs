//! The notes screen: header, list of notes, the selected note and the key
//! bar.
//!
//! From `SPLIT_COLS` columns the list and the note are side by side. Below
//! that (a tmux split) they take the whole screen in turn.
//!
//! Enter goes into the note, to read it: j/k then scroll it instead of
//! moving between notes, and Esc goes back to the list. Side by side, the
//! note's border lights up; narrow, the note takes the screen.

mod keys;

use ratatui::crossterm::event::{KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, HighlightSpacing, Padding, Paragraph, Row, Table, TableState};
use ratatui::{DefaultTerminal, Frame};

use crate::app::App;
use crate::error::Result;
use crate::model::{Id, Note, find};
use crate::ui::keymap::{self, Hint};
use crate::ui::message::{self, Action, Message};
use crate::ui::render::markdown::{self, Rendered};
use crate::ui::render::text::{fit, wrap_spans};
use crate::ui::theme::{ACCENT, CURSOR, DIM, LABEL_COLS, RED, SELECTED_BG, bold, fg, rounded_box};
use crate::ui::views::help::{self, Page};
use crate::ui::views::{note_editor, popup};
use crate::ui::widgets::frame::BOX_PADDING;
use crate::ui::widgets::{header, keybar};
use crate::ui::{Outcome, Screen, time};
use keys::{LIST_KEYS, ListAction, READ_KEYS, ReadAction};

const MIN_COLS: u16 = 40;
const MIN_ROWS: u16 = 8;
/// From this width the list and the note are shown side by side.
const SPLIT_COLS: u16 = 80;
/// "2026-11-17".
const DATE_COLS: usize = 10;
/// Share of the width the note list takes next to the selected note.
const LIST_PERCENT: u16 = 40;

/// A modal the notes screen asks the loop to open (see `ProblemsView`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    ConfirmDelete,
    NewNote,
    EditNote,
    /// The keys for the list, or for the note being read.
    Help,
}

/// State of the screen that is not app state.
#[derive(Default)]
pub struct NotesView {
    /// Selected row and scroll offset of the list.
    table: TableState,
    /// Rows the list showed in the last frame, for PageUp / PageDown.
    list_rows: usize,
    /// The last frame was narrower than `SPLIT_COLS`: one pane at a time.
    narrow: bool,
    /// Inside the selected note: keys scroll it (narrow: it is shown
    /// instead of the list).
    reading: bool,
    /// First row of the note shown while reading, and the note it is for
    /// (another note starts at the top).
    scroll: usize,
    scroll_note: Option<Id<Note>>,
    /// Last frame: the largest `scroll` that still fills the pane, and the
    /// rows of the note shown (for PageUp / PageDown).
    max_scroll: usize,
    note_rows: usize,
}

impl NotesView {
    /// Draw the notes screen, or a "too small" message below its minimum
    /// size.
    pub fn draw(&mut self, frame: &mut Frame, app: &App, message: &Message) {
        let area = frame.area();
        if area.width < MIN_COLS || area.height < MIN_ROWS {
            let msg = format!("Terminal too small (min {MIN_COLS}x{MIN_ROWS})");
            frame.render_widget(Line::styled(msg, fg(RED)), area);
            return;
        }
        self.narrow = area.width < SPLIT_COLS;

        let [top, body, bar] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(area);

        let summary = match app.notes.len() {
            1 => "1 note".to_string(),
            n => format!("{n} notes"),
        };
        header::draw(frame, top, Screen::Notes, &summary);
        if !self.narrow {
            let [list, note] =
                Layout::horizontal([Constraint::Percentage(LIST_PERCENT), Constraint::Fill(1)])
                    .areas(body);
            self.draw_list(frame, list, app);
            self.draw_note(frame, note, app);
        } else if self.is_reading(app) {
            self.draw_note(frame, body, app);
        } else {
            self.draw_list(frame, body, app);
        }
        keybar::draw(frame, bar, &self.hints(app), message);
    }

    /// Reading a note (there must be one to read).
    fn is_reading(&self, app: &App) -> bool {
        self.reading && app.selected_note().is_some()
    }

    fn draw_list(&mut self, frame: &mut Frame, area: Rect, app: &App) {
        // A space between the dates and the border.
        let block = rounded_box("Notes", DIM).padding(Padding::right(1));
        let inner = block.inner(area);
        frame.render_widget(block, area);
        self.list_rows = usize::from(inner.height);

        if app.notes.is_empty() {
            let text = vec![
                Line::raw(""),
                Line::styled("  No notes yet.", fg(DIM)),
                Line::from(vec![
                    Span::styled("  Press ", fg(DIM)),
                    Span::styled("a", bold(ACCENT)),
                    Span::styled(" to write one.", fg(DIM)),
                ]),
            ];
            frame.render_widget(Paragraph::new(text), inner);
            return;
        }

        // Columns: cursor mark (1) | title | date, one space between the
        // last two.
        let title_cols = usize::from(inner.width).saturating_sub(1 + DATE_COLS + 1);
        let widths = [
            Constraint::Length(title_cols as u16),
            Constraint::Length(DATE_COLS as u16),
        ];
        let rows = app.notes.iter().enumerate().map(|(i, n)| {
            let mut title_style = Style::new();
            if i == app.note_cursor {
                title_style = title_style.add_modifier(Modifier::BOLD);
            }
            Row::new([
                Cell::from(fit(&n.fields.title, title_cols)).style(title_style),
                Cell::from(time::date(n.updated_at)).style(fg(DIM)),
            ])
        });
        let table = Table::new(rows, widths)
            .column_spacing(1)
            .row_highlight_style(Style::new().bg(SELECTED_BG))
            .highlight_symbol(Span::styled(CURSOR, fg(ACCENT)))
            .highlight_spacing(HighlightSpacing::Always);
        self.table.select(Some(app.note_cursor));
        frame.render_stateful_widget(table, inner, &mut self.table);
    }

    /// The help for the list, or for the note being read.
    fn help_page(&self, app: &App) -> Page {
        let min = (MIN_COLS, MIN_ROWS);
        if self.is_reading(app) {
            Page::new("Reading a note", keymap::help_rows(READ_KEYS), min)
        } else {
            Page::new("Notes", keymap::help_rows(LIST_KEYS), min)
        }
    }

    /// The key bar hints for the list or the note being read.
    fn hints(&self, app: &App) -> Vec<Hint> {
        if self.is_reading(app) {
            return keymap::hints(READ_KEYS).map(|(_, h)| h).collect();
        }
        let has_note = app.selected_note().is_some();
        keymap::hints(LIST_KEYS)
            .filter(|(action, _)| {
                has_note
                    || !matches!(
                        action,
                        ListAction::Open | ListAction::Edit | ListAction::Delete
                    )
            })
            .map(|(_, h)| h)
            .collect()
    }

    /// Apply a key through `app`, or return what the loop should do: open
    /// a modal (see `open`) or quit.
    pub fn handle_key(&mut self, app: &mut App, key: KeyEvent) -> Outcome<Modal> {
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Outcome::Stay; // no Ctrl / Alt shortcuts on this screen
        }
        if self.is_reading(app) {
            return match keymap::action(READ_KEYS, key.code) {
                Some(action) => self.read_key(action),
                None => Outcome::Stay,
            };
        }
        let Some(action) = keymap::action(LIST_KEYS, key.code) else {
            return Outcome::Stay;
        };
        let page = self.list_rows.saturating_sub(1).max(1) as isize;
        let len = app.notes.len() as isize;

        match action {
            // These need a selected note.
            ListAction::Open | ListAction::Edit | ListAction::Delete
                if app.selected_note().is_none() => {}
            ListAction::Down => app.move_note_cursor(1),
            ListAction::Up => app.move_note_cursor(-1),
            ListAction::PageDown => app.move_note_cursor(page),
            ListAction::PageUp => app.move_note_cursor(-page),
            ListAction::First => app.move_note_cursor(-len),
            ListAction::Last => app.move_note_cursor(len),
            ListAction::Open => {
                self.reading = true;
                self.scroll = 0;
            }
            ListAction::New => return Outcome::Open(Modal::NewNote),
            ListAction::Edit => return Outcome::Open(Modal::EditNote),
            ListAction::Delete => return Outcome::Open(Modal::ConfirmDelete),
            ListAction::Quit => return Outcome::Quit,
            ListAction::Help => return Outcome::Open(Modal::Help),
        }
        Outcome::Stay
    }

    /// While reading a note (so one is selected): scroll it, or act on it.
    fn read_key(&mut self, action: ReadAction) -> Outcome<Modal> {
        let page = self.note_rows.saturating_sub(1).max(1) as isize;
        match action {
            ReadAction::Down => self.scroll_by(1),
            ReadAction::Up => self.scroll_by(-1),
            ReadAction::PageDown => self.scroll_by(page),
            ReadAction::PageUp => self.scroll_by(-page),
            ReadAction::Top => self.scroll = 0,
            ReadAction::Bottom => self.scroll = self.max_scroll,
            ReadAction::New => return Outcome::Open(Modal::NewNote),
            ReadAction::Edit => return Outcome::Open(Modal::EditNote),
            ReadAction::Delete => return Outcome::Open(Modal::ConfirmDelete),
            ReadAction::Back => self.reading = false,
            ReadAction::Help => return Outcome::Open(Modal::Help),
        }
        Outcome::Stay
    }

    fn scroll_by(&mut self, delta: isize) {
        self.scroll = self
            .scroll
            .saturating_add_signed(delta)
            .min(self.max_scroll);
    }

    /// The selected note (see `note_lines`): from the top, or from `scroll`
    /// while reading it. If it does not fit, the bottom border tells which
    /// rows are shown.
    fn draw_note(&mut self, frame: &mut Frame, area: Rect, app: &App) {
        let reading = self.is_reading(app);
        let border = if reading { ACCENT } else { DIM };
        let mut block = rounded_box("Note", border).padding(BOX_PADDING);
        let inner = block.inner(area);
        let Some(n) = app.selected_note() else {
            frame.render_widget(block, area);
            return;
        };
        if self.scroll_note != Some(n.id) {
            self.scroll_note = Some(n.id);
            self.scroll = 0;
        }

        // Already wrapped to the width: one line is one row.
        let rendered = note_lines(app, n, usize::from(inner.width));
        let total = rendered.lines.len();
        self.note_rows = usize::from(inner.height);
        self.max_scroll = total.saturating_sub(self.note_rows);
        self.scroll = self.scroll.min(self.max_scroll);
        let scroll = if reading { self.scroll } else { 0 };

        if self.max_scroll > 0 {
            // Where we are: "rows 1–20 of 45".
            let last = (scroll + self.note_rows).min(total);
            let at = format!(" rows {}–{last} of {total} ", scroll + 1);
            block = block.title_bottom(Line::styled(at, fg(DIM)).right_aligned());
        }
        frame.render_widget(block, area);
        rendered.draw(frame, inner, scroll);
    }

    /// Run a modal over this screen until it is answered.
    pub fn open(
        &mut self,
        terminal: &mut DefaultTerminal,
        app: &mut App,
        message: &mut Message,
        modal: Modal,
    ) -> Result<()> {
        match modal {
            Modal::ConfirmDelete => {
                let Some(n) = app.selected_note() else {
                    return Ok(());
                };
                let question = format!("Delete \"{}\"?", n.fields.title);
                let yes = popup::confirm(
                    terminal,
                    |f| self.draw(f, app, message),
                    "Delete note",
                    &question,
                )?;
                if yes {
                    let result = app.delete_selected_note();
                    message::report(message, Action::DeleteNote, result);
                }
            }
            Modal::NewNote => {
                note_editor::run(terminal, app, message, None)?;
            }
            Modal::Help => {
                let page = self.help_page(app);
                let app: &App = app;
                help::show(terminal, |f| self.draw(f, app, message), &page)?;
            }
            Modal::EditNote => {
                // A copy: the editor changes it, the list stays as it is.
                let existing = app.selected_note().cloned();
                if existing.is_some() {
                    note_editor::run(terminal, app, message, existing)?;
                }
            }
        }
        Ok(())
    }
}

/// A note as lines of at most `width` columns: title, dates, links and the
/// body rendered from Markdown. Also used by the note popup.
pub(super) fn note_lines(app: &App, n: &Note, width: usize) -> Rendered {
    let plain =
        |text: String, style: Style| wrap_spans(&[Span::styled(text, style)], width, &[], &[]);
    let mut lines = plain(
        n.fields.title.clone(),
        Style::new().add_modifier(Modifier::BOLD),
    );
    lines.extend(plain(dates(n), fg(DIM)));
    lines.push(Line::raw(""));
    lines.extend(links_lines("Topics", topic_names(app, n), width));
    lines.extend(links_lines("Problems", problem_names(app, n), width));
    if n.fields.body.trim().is_empty() {
        return Rendered::below(lines, Rendered::default());
    }
    lines.push(Line::raw(""));
    Rendered::below(lines, markdown::render(&n.fields.body, width))
}

/// "edited 2026-11-17 14:32 · created 2026-11-10", or only "created ..."
/// for a note never edited.
fn dates(n: &Note) -> String {
    if n.updated_at == n.created_at {
        format!("created {}", time::date_time(n.created_at))
    } else {
        format!(
            "edited {} · created {}",
            time::date_time(n.updated_at),
            time::date(n.created_at)
        )
    }
}

/// "Topics    Segment tree, Lazy propagation", or "—" for none; long lists
/// wrap under the names, not under the label.
fn links_lines(label: &str, names: Vec<String>, width: usize) -> Vec<Line<'static>> {
    let value = if names.is_empty() {
        Span::styled("—", fg(DIM))
    } else {
        Span::raw(names.join(", "))
    };
    let label = Span::styled(format!("{label:<LABEL_COLS$}"), fg(DIM));
    wrap_spans(
        &[value],
        width,
        &[label],
        &[Span::raw(" ".repeat(LABEL_COLS))],
    )
}

fn topic_names(app: &App, n: &Note) -> Vec<String> {
    n.fields
        .topic_ids
        .iter()
        .filter_map(|id| find(&app.topics, id))
        .map(|t| t.name.clone())
        .collect()
}

fn problem_names(app: &App, n: &Note) -> Vec<String> {
    n.fields
        .problem_ids
        .iter()
        .filter_map(|id| app.problem_names.get(&id).cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyCode;

    use super::*;
    use crate::db;
    use crate::model::{NoteFields, ProblemFields};

    /// An app with one problem and two notes, listed "Segment tree" (body,
    /// a topic and the problem) then "Empty"; the cursor on the first.
    fn app() -> App {
        let mut app = App::new(db::open_in_memory().unwrap()).unwrap();
        let p = ProblemFields {
            url: "https://cses.fi/problemset/task/1647".into(),
            ..ProblemFields::named("Static Range Minimum Queries", app.platforms[0].id)
        };
        app.save_problem(None, &p).unwrap().fresh();
        let problem_id = app.selected().unwrap().id;
        let topic = app.topics[0].clone();

        app.save_note(
            None,
            &NoteFields {
                title: "Empty".into(),
                ..NoteFields::default()
            },
        )
        .unwrap()
        .fresh();
        app.save_note(
            None,
            &NoteFields {
                title: "Segment tree".into(),
                body: "# Lazy propagation\nPush the pending update down.".into(),
                topic_ids: [topic.id].into_iter().collect(),
                problem_ids: [problem_id].into_iter().collect(),
            },
        )
        .unwrap()
        .fresh();
        app.note_cursor = 0;
        app
    }

    fn render(view: &mut NotesView, app: &App, message: &Message, cols: u16, rows: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(cols, rows)).unwrap();
        terminal
            .draw(|frame| view.draw(frame, app, message))
            .unwrap();
        let buffer = terminal.backend().buffer();
        (0..rows)
            .map(|y| {
                (0..cols)
                    .map(|x| buffer[(x, y)].symbol())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::from(code)
    }

    #[test]
    fn wide_shows_list_and_note_side_by_side() {
        let message = Message::default();
        let app = app();
        let screen = render(&mut NotesView::default(), &app, &message, 100, 16);
        println!("{screen}"); // visible with `cargo test -- --nocapture`

        assert!(screen.contains("2 Notes") && screen.contains("2 notes"));
        assert!(screen.contains("╭─ Notes ") && screen.contains("╭─ Note "));
        assert!(screen.contains("│▸Segment tree"));
        let today = time::date(app.notes[0].updated_at);
        assert!(screen.contains(&format!("{today} │")), "date column");
        assert!(screen.contains("│ Empty "), "no mark on other rows");
        assert!(screen.contains("created ")); // never edited: no "edited"
        assert!(screen.contains(&format!("Topics    {}", app.topics[0].name)));
        assert!(screen.contains("Problems  Static Range Minimum Queries"));
        assert!(screen.contains("# Lazy propagation"));
        assert!(screen.contains("d delete") && screen.contains("q quit"));
        assert!(screen.contains("enter open"));
        assert!(!screen.contains(" rows "), "it fits: no position");
    }

    #[test]
    fn note_without_links_shows_dashes() {
        let message = Message::default();
        let mut app = app();
        app.note_cursor = 1; // "Empty"
        let screen = render(&mut NotesView::default(), &app, &message, 100, 16);
        assert!(screen.contains("Topics    —") && screen.contains("Problems  —"));
    }

    #[test]
    fn empty_state() {
        let message = Message::default();
        let app = App::new(db::open_in_memory().unwrap()).unwrap();
        let screen = render(&mut NotesView::default(), &app, &message, 100, 16);
        assert!(screen.contains("No notes yet.") && screen.contains("Press a to write one."));
        assert!(screen.contains("0 notes"));
        assert!(screen.contains("a new") && !screen.contains("d delete"));
    }

    #[test]
    fn narrow_shows_one_pane_at_a_time() {
        let message = Message::default();
        let mut app = app();
        let mut view = NotesView::default();

        let list = render(&mut view, &app, &message, 60, 16);
        println!("{list}");
        assert!(list.contains("╭─ Notes ") && !list.contains("╭─ Note "));
        assert!(list.contains("enter open"));

        assert_eq!(
            view.handle_key(&mut app, key(KeyCode::Enter)),
            Outcome::Stay
        );
        let note = render(&mut view, &app, &message, 60, 16);
        println!("{note}");
        assert!(note.contains("╭─ Note ") && !note.contains("╭─ Notes "));
        assert!(note.contains("Problems  Static Range Minimum Queries"));
        assert!(note.contains("j/k scroll") && note.contains("esc back"));
        assert!(!note.contains("q quit"));

        // q goes back to the list; it does not quit.
        let q = key(KeyCode::Char('q'));
        assert_eq!(view.handle_key(&mut app, q), Outcome::Stay);
        assert!(render(&mut view, &app, &message, 60, 16).contains("╭─ Notes "));

        view.handle_key(&mut app, key(KeyCode::Enter));
        view.handle_key(&mut app, key(KeyCode::Esc));
        assert!(render(&mut view, &app, &message, 60, 16).contains("╭─ Notes "));
    }

    #[test]
    fn a_writes_e_edits_enter_opens() {
        let message = Message::default();
        let mut app = app();
        let mut view = NotesView::default();
        render(&mut view, &app, &message, 100, 16); // wide
        let k = |c| key(KeyCode::Char(c));
        assert_eq!(
            view.handle_key(&mut app, k('a')),
            Outcome::Open(Modal::NewNote)
        );
        assert_eq!(
            view.handle_key(&mut app, k('e')),
            Outcome::Open(Modal::EditNote)
        );
        let enter = key(KeyCode::Enter);
        assert_eq!(view.handle_key(&mut app, enter), Outcome::Stay);
        assert!(view.reading);
        // Inside the note, e still edits; Enter does nothing more.
        assert_eq!(
            view.handle_key(&mut app, k('e')),
            Outcome::Open(Modal::EditNote)
        );
        assert_eq!(view.handle_key(&mut app, enter), Outcome::Stay);
        assert!(view.reading);

        let mut empty = App::new(db::open_in_memory().unwrap()).unwrap();
        assert_eq!(
            view.handle_key(&mut empty, k('a')),
            Outcome::Open(Modal::NewNote)
        );
        assert_eq!(view.handle_key(&mut empty, k('e')), Outcome::Stay);
        assert_eq!(view.handle_key(&mut empty, enter), Outcome::Stay);
    }

    #[test]
    fn while_reading_a_writes_and_d_deletes() {
        let message = Message::default();
        let mut app = app();
        let mut view = NotesView::default();
        render(&mut view, &app, &message, 100, 16);
        view.handle_key(&mut app, key(KeyCode::Enter));
        assert!(view.reading);
        let k = |c| key(KeyCode::Char(c));
        assert_eq!(
            view.handle_key(&mut app, k('a')),
            Outcome::Open(Modal::NewNote)
        );
        assert_eq!(
            view.handle_key(&mut app, k('d')),
            Outcome::Open(Modal::ConfirmDelete)
        );
        assert!(view.reading, "still reading until the popup answers");
    }

    #[test]
    fn a_narrow_reading_bar_keeps_the_way_back_and_help() {
        let message = Message::default();
        let mut app = app();
        let mut view = NotesView::default();
        render(&mut view, &app, &message, 40, 16);
        view.handle_key(&mut app, key(KeyCode::Enter));
        let screen = render(&mut view, &app, &message, 40, 16);
        println!("{screen}");
        let bar = screen.lines().last().unwrap();
        assert!(bar.contains("esc back") && bar.contains("? help"), "{bar}");
        assert!(!bar.contains("e edit"), "dropped before the way back");
    }

    #[test]
    fn question_mark_opens_the_help_for_the_list_or_the_note() {
        let message = Message::default();
        let mut app = app();
        let mut view = NotesView::default();
        render(&mut view, &app, &message, 100, 16);
        let question = key(KeyCode::Char('?'));
        let min = (MIN_COLS, MIN_ROWS);

        assert_eq!(
            view.handle_key(&mut app, question),
            Outcome::Open(Modal::Help)
        );
        let list = Page::new("Notes", keymap::help_rows(LIST_KEYS), min);
        assert_eq!(view.help_page(&app), list);

        view.handle_key(&mut app, key(KeyCode::Enter));
        assert_eq!(
            view.handle_key(&mut app, question),
            Outcome::Open(Modal::Help)
        );
        let reading = Page::new("Reading a note", keymap::help_rows(READ_KEYS), min);
        assert_eq!(view.help_page(&app), reading);
        assert!(view.reading, "still reading under the help");
    }

    #[test]
    fn keys_move_delete_and_quit() {
        let message = Message::default();
        let mut app = app();
        let mut view = NotesView::default();
        render(&mut view, &app, &message, 100, 16);

        view.handle_key(&mut app, key(KeyCode::Char('j')));
        assert_eq!(app.selected_note().unwrap().fields.title, "Empty");
        view.handle_key(&mut app, key(KeyCode::Char('g')));
        assert_eq!(app.note_cursor, 0);

        let d = key(KeyCode::Char('d'));
        assert_eq!(
            view.handle_key(&mut app, d),
            Outcome::Open(Modal::ConfirmDelete)
        );
        assert_eq!(app.notes.len(), 2, "nothing deleted before the answer");

        // Esc never quits; q does on the list.
        assert_eq!(view.handle_key(&mut app, key(KeyCode::Esc)), Outcome::Stay);
        let q = key(KeyCode::Char('q'));
        assert_eq!(view.handle_key(&mut app, q), Outcome::Quit);

        let mut empty = App::new(db::open_in_memory().unwrap()).unwrap();
        assert_eq!(view.handle_key(&mut empty, d), Outcome::Stay);
    }

    /// `app()` plus a note of 40 body lines, selected.
    fn app_with_long_note() -> App {
        let mut app = app();
        let body: Vec<String> = (1..=40).map(|i| format!("line {i}")).collect();
        app.save_note(
            None,
            &NoteFields {
                title: "Long".into(),
                body: body.join("\n"),
                ..NoteFields::default()
            },
        )
        .unwrap()
        .fresh();
        app.note_cursor = app
            .notes
            .iter()
            .position(|n| n.fields.title == "Long")
            .unwrap();
        app
    }

    #[test]
    fn enter_reads_the_note_and_scrolls_it() {
        let message = Message::default();
        let mut app = app_with_long_note();
        let mut view = NotesView::default();
        let screen = render(&mut view, &app, &message, 100, 20);
        println!("{screen}");
        // Title, dates, blank, topics, problems, blank, then 40 lines; the
        // pane has 20 - header - key bar - borders - top padding = 15 rows.
        assert_eq!(view.note_rows, 15);
        assert!(
            screen.contains(" rows 1–15 of 46 "),
            "position on the border"
        );
        assert!(screen.contains("line 9") && !screen.contains("line 10"));

        // On the list, j moves to the next note and nothing scrolls.
        view.handle_key(&mut app, key(KeyCode::Char('j')));
        assert_ne!(app.selected_note().unwrap().fields.title, "Long");
        view.handle_key(&mut app, key(KeyCode::Char('k')));

        view.handle_key(&mut app, key(KeyCode::Enter));
        let cursor = app.note_cursor;
        view.handle_key(&mut app, key(KeyCode::Char('j')));
        assert_eq!(app.note_cursor, cursor, "j scrolls, the cursor stays");
        let screen = render(&mut view, &app, &message, 100, 20);
        println!("{screen}");
        assert!(screen.contains(" rows 2–16 of 46 ") && screen.contains("line 10"));
        assert!(screen.contains("j/k scroll") && screen.contains("esc back"));

        view.handle_key(&mut app, key(KeyCode::Char('G')));
        assert_eq!(view.scroll, 46 - 15);
        view.handle_key(&mut app, key(KeyCode::Char('j'))); // at the end
        assert_eq!(view.scroll, 46 - 15);
        assert!(render(&mut view, &app, &message, 100, 20).contains("line 40"));
        view.handle_key(&mut app, key(KeyCode::PageUp));
        assert_eq!(view.scroll, 46 - 15 - 14);

        // Back to the list: the note shows from the top again.
        assert_eq!(view.handle_key(&mut app, key(KeyCode::Esc)), Outcome::Stay);
        assert!(!view.reading);
        assert!(render(&mut view, &app, &message, 100, 20).contains(" rows 1–15 of 46 "));
        view.handle_key(&mut app, key(KeyCode::Enter));
        assert_eq!(view.scroll, 0, "each time from the top");
        // q backs out of reading instead of quitting.
        let q = key(KeyCode::Char('q'));
        assert_eq!(view.handle_key(&mut app, q), Outcome::Stay);
        assert!(!view.reading);
    }

    #[test]
    fn narrow_reading_scrolls_too() {
        let message = Message::default();
        let mut app = app_with_long_note();
        let mut view = NotesView::default();
        render(&mut view, &app, &message, 60, 20);
        view.handle_key(&mut app, key(KeyCode::Char('l')));
        render(&mut view, &app, &message, 60, 20); // the note is measured when drawn
        view.handle_key(&mut app, key(KeyCode::Char(' ')));
        let screen = render(&mut view, &app, &message, 60, 20);
        println!("{screen}");
        assert!(screen.contains(" rows 15–29 of 46 "));
        view.handle_key(&mut app, key(KeyCode::Char('h')));
        assert!(render(&mut view, &app, &message, 60, 20).contains("╭─ Notes "));
    }

    #[test]
    fn another_note_starts_at_the_top() {
        let message = Message::default();
        let mut app = app_with_long_note();
        let mut view = NotesView::default();
        render(&mut view, &app, &message, 100, 20);
        view.handle_key(&mut app, key(KeyCode::Enter));
        view.handle_key(&mut app, key(KeyCode::Char('G')));
        // As after deleting it: the cursor lands on another note.
        app.note_cursor = (app.note_cursor + 1) % app.notes.len();
        render(&mut view, &app, &message, 100, 20);
        assert_eq!(view.scroll, 0);
    }

    #[test]
    fn too_small_terminal() {
        let screen = render(
            &mut NotesView::default(),
            &app(),
            &Message::default(),
            39,
            10,
        );
        assert!(screen.starts_with("Terminal too small (min 40x8)"));
    }
}
