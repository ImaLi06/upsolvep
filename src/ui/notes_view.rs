//! The notes screen: header, list of notes, the selected note and the key
//! bar.
//!
//! From `SPLIT_COLS` columns the list and the note are side by side. Below
//! that (a tmux split) they take the whole screen in turn: Enter opens the
//! note, Esc goes back to the list.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, HighlightSpacing, Padding, Paragraph, Row, Table, TableState};
use ratatui::{DefaultTerminal, Frame};

use super::text::{fit, wrap_spans};
use super::theme::{ACCENT, CURSOR, DIM, RED, SELECTED_BG, bold, fg, rounded_box};
use super::{Screen, header, keybar, markdown, note_editor, popup, time};
use crate::app::App;
use crate::error::Result;
use crate::model::{Note, find};

const MIN_COLS: u16 = 40;
const MIN_ROWS: u16 = 8;
/// From this width the list and the note are shown side by side.
const SPLIT_COLS: u16 = 80;
/// "2026-11-17".
const DATE_COLS: usize = 10;

/// A modal the notes screen asks the loop to open (see `ProblemsView`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    ConfirmDelete,
    NewNote,
    EditNote,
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
    /// Narrow only: the selected note is shown instead of the list.
    reading: bool,
}

impl NotesView {
    pub fn draw(&mut self, frame: &mut Frame, app: &App) {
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
                Layout::horizontal([Constraint::Percentage(40), Constraint::Fill(1)]).areas(body);
            self.draw_list(frame, list, app);
            draw_note(frame, note, app);
        } else if self.is_reading(app) {
            draw_note(frame, body, app);
        } else {
            self.draw_list(frame, body, app);
        }
        keybar::draw(frame, bar, &self.hints(app), &app.message);
    }

    /// Narrow and reading a note (there must be one to read).
    fn is_reading(&self, app: &App) -> bool {
        self.narrow && self.reading && app.selected_note().is_some()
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
                Cell::from(fit(&n.title, title_cols)).style(title_style),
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

    fn hints(&self, app: &App) -> Vec<(&'static str, &'static str)> {
        let mut hints = Vec::new();
        if self.is_reading(app) {
            hints.push(("esc", "back"));
        } else if self.narrow && app.selected_note().is_some() {
            hints.push(("enter", "open"));
        }
        if !self.is_reading(app) {
            hints.push(("a", "new"));
        }
        if app.selected_note().is_some() {
            hints.push(("e", "edit"));
            hints.push(("d", "delete"));
        }
        if !self.is_reading(app) {
            hints.push(("q", "quit")); // when reading, q goes back like esc
        }
        hints
    }

    /// Apply a key: either directly through `app`, or by returning the
    /// modal to open (see `open`).
    pub fn handle_key(&mut self, app: &mut App, key: KeyEvent) -> Option<Modal> {
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return None; // no Ctrl / Alt shortcuts on this screen
        }
        let page = self.list_rows.saturating_sub(1).max(1) as isize;
        let len = app.notes.len() as isize;
        let reading = self.is_reading(app);

        match key.code {
            KeyCode::Char('j') | KeyCode::Down => app.move_note_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => app.move_note_cursor(-1),
            KeyCode::PageDown => app.move_note_cursor(page),
            KeyCode::PageUp => app.move_note_cursor(-page),
            KeyCode::Char('g') | KeyCode::Home => app.move_note_cursor(-len),
            KeyCode::Char('G') | KeyCode::End => app.move_note_cursor(len),
            KeyCode::Char('a') => return Some(Modal::NewNote),
            KeyCode::Char('e') if app.selected_note().is_some() => {
                return Some(Modal::EditNote);
            }
            KeyCode::Char('d') if app.selected_note().is_some() => {
                return Some(Modal::ConfirmDelete);
            }
            // Back to the list. Esc never quits.
            KeyCode::Esc | KeyCode::Char('q' | 'h') | KeyCode::Left if reading => {
                self.reading = false;
            }
            KeyCode::Char('q') => app.quit = true,
            // Narrow: open the note first; Enter on it (or when wide) edits.
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right if self.narrow && !reading => {
                self.reading = true;
            }
            KeyCode::Enter if app.selected_note().is_some() => return Some(Modal::EditNote),
            _ => {}
        }
        None
    }

    /// Run a modal over this screen until it is answered.
    pub fn open(
        &mut self,
        terminal: &mut DefaultTerminal,
        app: &mut App,
        modal: Modal,
    ) -> Result<()> {
        match modal {
            Modal::ConfirmDelete => {
                let Some(n) = app.selected_note() else {
                    return Ok(());
                };
                let question = format!("Delete \"{}\"?", n.title);
                let yes =
                    popup::confirm(terminal, |f| self.draw(f, app), "Delete note", &question)?;
                if yes {
                    app.delete_selected_note();
                }
            }
            Modal::NewNote => {
                note_editor::run(terminal, app, None)?;
            }
            Modal::EditNote => {
                // A copy: the editor changes it, the list stays as it is.
                let existing = app.selected_note().cloned();
                if existing.is_some() {
                    note_editor::run(terminal, app, existing)?;
                }
            }
        }
        Ok(())
    }
}

/// The selected note (see `note_lines`).
fn draw_note(frame: &mut Frame, area: Rect, app: &App) {
    let block = rounded_box("Note", DIM).padding(Padding::new(2, 2, 1, 0));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(n) = app.selected_note() else { return };
    // Rows past the bottom are clipped.
    let lines = note_lines(app, n, usize::from(inner.width));
    frame.render_widget(Paragraph::new(lines), inner);
}

/// A note as lines of at most `width` columns: title, dates, links and the
/// body rendered from Markdown. Also used by the note popup.
pub(super) fn note_lines(app: &App, n: &Note, width: usize) -> Vec<Line<'static>> {
    let plain =
        |text: String, style: Style| wrap_spans(&[Span::styled(text, style)], width, &[], &[]);
    let mut lines = plain(n.title.clone(), Style::new().add_modifier(Modifier::BOLD));
    lines.extend(plain(dates(n), fg(DIM)));
    lines.push(Line::raw(""));
    lines.extend(links_lines("Topics", topic_names(app, n), width));
    lines.extend(links_lines("Problems", problem_names(app, n), width));
    if !n.body.trim().is_empty() {
        lines.push(Line::raw(""));
        lines.extend(markdown::render(&n.body, width));
    }
    lines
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
    let label = Span::styled(format!("{label:<10}"), fg(DIM));
    wrap_spans(&[value], width, &[label], &[Span::raw(" ".repeat(10))])
}

fn topic_names(app: &App, n: &Note) -> Vec<String> {
    n.topic_ids
        .iter()
        .filter_map(|id| find(&app.topics, id))
        .map(|t| t.name.clone())
        .collect()
}

fn problem_names(app: &App, n: &Note) -> Vec<String> {
    n.problem_ids
        .iter()
        .filter_map(|id| app.problem_names.get(&id).cloned())
        .collect()
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::db;
    use crate::model::Problem;

    /// An app with one problem and two notes, listed "Segment tree" (body,
    /// a topic and the problem) then "Empty"; the cursor on the first.
    fn app() -> App {
        let mut app = App::new(db::open_in_memory().unwrap()).unwrap();
        let p = Problem {
            name: "Static Range Minimum Queries".into(),
            url: "https://cses.fi/problemset/task/1647".into(),
            platform_id: app.platforms[0].id,
            ..Problem::default()
        };
        assert!(app.save_problem(&p));
        let problem_id = app.selected().unwrap().id;
        let topic = app.topics[0].clone();

        assert!(app.save_note(&Note {
            title: "Empty".into(),
            ..Note::default()
        }));
        assert!(app.save_note(&Note {
            title: "Segment tree".into(),
            body: "# Lazy propagation\nPush the pending update down.".into(),
            topic_ids: [topic.id].into_iter().collect(),
            problem_ids: [problem_id].into_iter().collect(),
            ..Note::default()
        }));
        app.note_cursor = 0;
        app
    }

    fn render(view: &mut NotesView, app: &App, cols: u16, rows: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(cols, rows)).unwrap();
        terminal.draw(|frame| view.draw(frame, app)).unwrap();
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
        let app = app();
        let screen = render(&mut NotesView::default(), &app, 100, 16);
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
        assert!(!screen.contains("enter open"));
    }

    #[test]
    fn note_without_links_shows_dashes() {
        let mut app = app();
        app.note_cursor = 1; // "Empty"
        let screen = render(&mut NotesView::default(), &app, 100, 16);
        assert!(screen.contains("Topics    —") && screen.contains("Problems  —"));
    }

    #[test]
    fn empty_state() {
        let app = App::new(db::open_in_memory().unwrap()).unwrap();
        let screen = render(&mut NotesView::default(), &app, 100, 16);
        assert!(screen.contains("No notes yet.") && screen.contains("Press a to write one."));
        assert!(screen.contains("0 notes"));
        assert!(screen.contains("a new") && !screen.contains("d delete"));
    }

    #[test]
    fn narrow_shows_one_pane_at_a_time() {
        let mut app = app();
        let mut view = NotesView::default();

        let list = render(&mut view, &app, 60, 16);
        println!("{list}");
        assert!(list.contains("╭─ Notes ") && !list.contains("╭─ Note "));
        assert!(list.contains("enter open"));

        assert_eq!(view.handle_key(&mut app, key(KeyCode::Enter)), None);
        let note = render(&mut view, &app, 60, 16);
        println!("{note}");
        assert!(note.contains("╭─ Note ") && !note.contains("╭─ Notes "));
        assert!(note.contains("Problems  Static Range Minimum Queries"));
        assert!(note.contains("esc back") && !note.contains("q quit"));

        // q goes back to the list; it does not quit.
        view.handle_key(&mut app, key(KeyCode::Char('q')));
        assert!(!app.quit);
        assert!(render(&mut view, &app, 60, 16).contains("╭─ Notes "));

        view.handle_key(&mut app, key(KeyCode::Enter));
        view.handle_key(&mut app, key(KeyCode::Esc));
        assert!(render(&mut view, &app, 60, 16).contains("╭─ Notes "));
    }

    #[test]
    fn a_writes_e_and_enter_edit() {
        let mut app = app();
        let mut view = NotesView::default();
        render(&mut view, &app, 100, 16); // wide
        let k = |c| key(KeyCode::Char(c));
        assert_eq!(view.handle_key(&mut app, k('a')), Some(Modal::NewNote));
        assert_eq!(view.handle_key(&mut app, k('e')), Some(Modal::EditNote));
        let enter = key(KeyCode::Enter);
        assert_eq!(view.handle_key(&mut app, enter), Some(Modal::EditNote));
        assert!(!view.reading);

        // Narrow: Enter opens the note, then edits it.
        render(&mut view, &app, 60, 16);
        assert_eq!(view.handle_key(&mut app, enter), None);
        assert!(view.reading);
        assert_eq!(view.handle_key(&mut app, enter), Some(Modal::EditNote));

        let mut empty = App::new(db::open_in_memory().unwrap()).unwrap();
        assert_eq!(view.handle_key(&mut empty, k('a')), Some(Modal::NewNote));
        assert_eq!(view.handle_key(&mut empty, k('e')), None);
        assert_eq!(view.handle_key(&mut empty, enter), None);
    }

    #[test]
    fn keys_move_delete_and_quit() {
        let mut app = app();
        let mut view = NotesView::default();
        render(&mut view, &app, 100, 16);

        view.handle_key(&mut app, key(KeyCode::Char('j')));
        assert_eq!(app.selected_note().unwrap().title, "Empty");
        view.handle_key(&mut app, key(KeyCode::Char('g')));
        assert_eq!(app.note_cursor, 0);

        let d = key(KeyCode::Char('d'));
        assert_eq!(view.handle_key(&mut app, d), Some(Modal::ConfirmDelete));
        assert_eq!(app.notes.len(), 2, "nothing deleted before the answer");

        // Esc never quits; q does on the list.
        view.handle_key(&mut app, key(KeyCode::Esc));
        assert!(!app.quit);
        view.handle_key(&mut app, key(KeyCode::Char('q')));
        assert!(app.quit);

        let mut empty = App::new(db::open_in_memory().unwrap()).unwrap();
        assert_eq!(view.handle_key(&mut empty, d), None);
    }

    #[test]
    fn too_small_terminal() {
        let screen = render(&mut NotesView::default(), &app(), 39, 10);
        assert!(screen.starts_with("Terminal too small (min 40x8)"));
    }
}
