//! The main screen: header, problem list, details of the selected problem,
//! its notes and the key bar.
//!
//! The notes panel sits under the details when the terminal has at least
//! `NOTES_MIN_ROWS` rows. `n` moves the focus into it (j/k choose a note,
//! Enter reads it in a popup, Esc goes back); with the panel hidden, `n`
//! opens the notes directly.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Cell, HighlightSpacing, List, ListItem, ListState, Padding, Paragraph, Row,
    Table, TableState,
};
use ratatui::{DefaultTerminal, Frame};

use crate::app::App;
use crate::error::Result;
use crate::model::{FilterStatus, Id, Note, Platform, Problem, Topic, find};
use crate::ui::message::{self, Action, Message};
use crate::ui::render::text::{fit, width, wrap_columns};
use crate::ui::theme::{ACCENT, CURSOR, DIM, GREEN, RED, SELECTED_BG, bold, fg, rgb, rounded_box};
use crate::ui::views::{filter_view, note_popup, popup, problem_form};
use crate::ui::widgets::picker::{self, PickerItem};
use crate::ui::widgets::{header, keybar};
use crate::ui::{Outcome, Screen};

const MIN_COLS: u16 = 80;
const MIN_ROWS: u16 = 14;

const PLATFORM_COLS: usize = 11;
/// The notes panel is shown from this many terminal rows; below, the
/// details need all the height.
const NOTES_MIN_ROWS: u16 = 20;
/// Height of the notes panel: 4 notes and the borders.
const NOTES_ROWS: u16 = 6;

pub fn status_name(s: FilterStatus) -> &'static str {
    match s {
        FilterStatus::All => "all",
        FilterStatus::Unsolved => "unsolved",
        FilterStatus::Solved => "solved",
    }
}

/// A modal the main screen asks the loop to open. Modals need the terminal
/// (they run their own key loop), so `handle_key` only names them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Modal {
    ConfirmDelete,
    AddProblem,
    EditProblem,
    Filter,
    /// Read this note in a popup.
    ViewNote(Id<Note>),
    /// The notes panel is hidden: choose one of the selected problem's
    /// notes (if it has more than one), then read it.
    ChooseNote,
}

/// Which part of the screen gets the keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Focus {
    #[default]
    List,
    Notes,
}

/// State of the screen that is not app state.
#[derive(Default)]
pub struct ProblemsView {
    /// Selected row and scroll offset of the list. ratatui moves the
    /// offset so the selected row stays visible.
    table: TableState,
    /// Rows the list showed in the last frame, for PageUp / PageDown.
    list_rows: usize,
    focus: Focus,
    /// Selected note in the notes panel and its scroll offset.
    notes: ListState,
    /// The last frame showed the notes panel.
    notes_panel: bool,
}

impl ProblemsView {
    pub fn draw(&mut self, frame: &mut Frame, app: &App, message: &Message) {
        let area = frame.area();
        if area.width < MIN_COLS || area.height < MIN_ROWS {
            let msg = format!("Terminal too small (min {MIN_COLS}x{MIN_ROWS})");
            frame.render_widget(Line::styled(msg, fg(RED)), area);
            return;
        }

        let [header, body, bar] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(area);
        let [list, right] =
            Layout::horizontal([Constraint::Percentage(60), Constraint::Fill(1)]).areas(body);

        draw_header(frame, header, app);
        self.draw_list(frame, list, app);
        self.notes_panel = area.height >= NOTES_MIN_ROWS;
        if self.notes_panel {
            let [details, notes] =
                Layout::vertical([Constraint::Fill(1), Constraint::Length(NOTES_ROWS)])
                    .areas(right);
            draw_details(frame, details, app);
            self.draw_notes(frame, notes, app);
        } else {
            draw_details(frame, right, app);
        }
        self.draw_keybar(frame, bar, app, message);
    }

    /// The notes of the selected problem. Focused: accent border and the
    /// cursor on a note; otherwise "n focus" on the bottom border tells how
    /// to get in.
    fn draw_notes(&mut self, frame: &mut Frame, area: Rect, app: &App) {
        let notes = selected_notes(app);
        let focused = self.focus == Focus::Notes;
        let border = if focused { ACCENT } else { DIM };
        let mut block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(fg(border))
            .title(Line::from(vec![
                Span::styled("─", fg(border)),
                Span::styled(" Notes ", bold(ACCENT)),
                Span::styled(format!("({}) ", notes.len()), fg(DIM)),
            ]));
        if !focused && !notes.is_empty() {
            block = block.title_bottom(
                Line::from(vec![
                    Span::styled(" n ", bold(ACCENT)),
                    Span::styled("focus ", fg(DIM)),
                ])
                .right_aligned(),
            );
        }
        let inner = block.inner(area);
        frame.render_widget(block, area);

        if notes.is_empty() {
            frame.render_widget(Line::styled("  No notes", fg(DIM)), inner);
            return;
        }
        let cols = usize::from(inner.width).saturating_sub(2);
        let items: Vec<ListItem> = notes
            .iter()
            .map(|n| ListItem::new(format!(" {}", fit(&n.fields.title, cols))))
            .collect();
        let list = List::new(items)
            .highlight_style(Style::new().bg(SELECTED_BG).add_modifier(Modifier::BOLD))
            .highlight_symbol(Span::styled(CURSOR, fg(ACCENT)))
            .highlight_spacing(HighlightSpacing::Always);
        // No cursor while the focus is on the problem list.
        if !focused {
            self.notes.select(None);
        }
        frame.render_stateful_widget(list, inner, &mut self.notes);
    }

    fn draw_list(&mut self, frame: &mut Frame, area: Rect, app: &App) {
        let block = rounded_box("Problems", DIM);
        let inner = block.inner(area);
        frame.render_widget(block, area);
        self.list_rows = usize::from(inner.height);

        if app.problems.is_empty() {
            let text = vec![
                Line::raw(""),
                Line::styled("  No problems match the filter.", fg(DIM)),
                Line::from(vec![
                    Span::styled("  Press ", fg(DIM)),
                    Span::styled("a", bold(ACCENT)),
                    Span::styled(" to add one.", fg(DIM)),
                ]),
            ];
            frame.render_widget(Paragraph::new(text), inner);
            return;
        }

        // Columns: cursor mark (1) | " ✓" | name | platform | topics, one
        // space between the last four.
        let w = usize::from(inner.width);
        let topic_cols = (w / 3).min(24);
        let name_cols = w.saturating_sub(1 + 2 + PLATFORM_COLS + topic_cols + 3);
        let widths = [
            Constraint::Length(2),
            Constraint::Length(name_cols as u16),
            Constraint::Length(PLATFORM_COLS as u16),
            Constraint::Length(topic_cols as u16),
        ];

        let rows = app.problems.iter().enumerate().map(|(i, p)| {
            let selected = i == app.cursor;
            let mark = if p.fields.solved {
                Cell::from(" ✓").style(bold(GREEN))
            } else {
                Cell::from(" ○").style(fg(DIM))
            };
            let mut name_style = Style::new();
            if selected {
                name_style = name_style.add_modifier(Modifier::BOLD);
            }
            let name = Cell::from(fit(&p.fields.name, name_cols)).style(name_style);
            Row::new([
                mark,
                name,
                platform_cell(app, p),
                topics_cell(app, p, topic_cols),
            ])
        });

        let table = Table::new(rows, widths)
            .column_spacing(1)
            .row_highlight_style(Style::new().bg(SELECTED_BG))
            // Space for the mark on every row, so columns never shift.
            .highlight_symbol(Span::styled(CURSOR, fg(ACCENT)))
            .highlight_spacing(HighlightSpacing::Always);
        self.table.select(Some(app.cursor));
        frame.render_stateful_widget(table, inner, &mut self.table);
    }

    /// Apply a key through `app`, or return what the loop should do: open
    /// a modal (see `open`) or quit.
    pub fn handle_key(
        &mut self,
        app: &mut App,
        message: &mut Message,
        key: KeyEvent,
    ) -> Outcome<Modal> {
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Outcome::Stay; // no Ctrl / Alt shortcuts on this screen (Ctrl-C: see Ui)
        }
        // The notes may have gone (deleted on the notes screen).
        if self.focus == Focus::Notes && selected_notes(app).is_empty() {
            self.focus = Focus::List;
        }
        if self.focus == Focus::Notes {
            return self.notes_key(app, key);
        }
        let page = self.list_rows.saturating_sub(1).max(1) as isize;
        let len = app.problems.len() as isize;

        match key.code {
            KeyCode::Char('j') | KeyCode::Down => app.move_cursor(1),
            KeyCode::Char('k') | KeyCode::Up => app.move_cursor(-1),
            KeyCode::PageDown => app.move_cursor(page),
            KeyCode::PageUp => app.move_cursor(-page),
            KeyCode::Char('g') | KeyCode::Home => app.move_cursor(-len),
            KeyCode::Char('G') | KeyCode::End => app.move_cursor(len),
            KeyCode::Char(' ') => {
                let result = app.toggle_solved();
                message::report(message, Action::UpdateProblem, result);
            }
            KeyCode::Char('s') => {
                let result = app.cycle_status();
                message::report(message, Action::SaveFilter, result);
            }
            KeyCode::Char('q') => return Outcome::Quit,
            KeyCode::Char('d') if app.selected().is_some() => {
                return Outcome::Open(Modal::ConfirmDelete);
            }
            KeyCode::Char('a') => return Outcome::Open(Modal::AddProblem),
            KeyCode::Char('e') | KeyCode::Enter if app.selected().is_some() => {
                return Outcome::Open(Modal::EditProblem);
            }
            // TEMPORARY: the filter popup comes in step 5d.
            KeyCode::Char('f') => return Outcome::Open(Modal::Filter),
            KeyCode::Char('n') if app.selected().is_some() => {
                if selected_notes(app).is_empty() {
                    message.info("This problem has no notes".into());
                } else if self.notes_panel {
                    self.focus = Focus::Notes;
                    self.notes.select(Some(0));
                } else {
                    return Outcome::Open(Modal::ChooseNote);
                }
            }
            _ => {}
        }
        Outcome::Stay
    }

    /// Keys while the notes panel has the focus.
    fn notes_key(&mut self, app: &App, key: KeyEvent) -> Outcome<Modal> {
        let notes = selected_notes(app);
        let last = notes.len() - 1; // not empty: see handle_key
        let row = self.notes.selected().unwrap_or(0).min(last);
        let to = |row: usize| Some(row.min(last));
        match key.code {
            KeyCode::Char('j') | KeyCode::Down => self.notes.select(to(row + 1)),
            KeyCode::Char('k') | KeyCode::Up => self.notes.select(to(row.saturating_sub(1))),
            KeyCode::Char('g') | KeyCode::Home => self.notes.select(Some(0)),
            KeyCode::Char('G') | KeyCode::End => self.notes.select(Some(last)),
            KeyCode::Enter | KeyCode::Char('l') | KeyCode::Right => {
                return Outcome::Open(Modal::ViewNote(notes[row].id));
            }
            // Back to the problem list. q backs out too: it never quits
            // from inside a panel.
            KeyCode::Esc | KeyCode::Char('n' | 'q' | 'h') | KeyCode::Left => {
                self.focus = Focus::List
            }
            _ => {}
        }
        Outcome::Stay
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
                let Some(p) = app.selected() else {
                    return Ok(());
                };
                let question = format!("Delete \"{}\"?", p.fields.name);
                // The closure borrows app only while the popup draws.
                let yes = popup::confirm(
                    terminal,
                    |f| self.draw(f, app, message),
                    "Delete problem",
                    &question,
                )?;
                if yes {
                    let result = app.delete_selected();
                    message::report(message, Action::DeleteProblem, result);
                }
            }
            Modal::AddProblem => {
                problem_form::run(terminal, self, app, message, None)?;
            }
            Modal::EditProblem => {
                // A copy: the form edits it, the list stays as it is.
                let existing = app.selected().cloned();
                if existing.is_some() {
                    problem_form::run(terminal, self, app, message, existing)?;
                }
            }
            Modal::Filter => filter_view::run(terminal, self, app, message)?,
            Modal::ViewNote(id) => {
                let app: &App = app; // only read from here on
                if let Some(n) = app.notes.iter().find(|n| n.id == id) {
                    note_popup::show(terminal, |f| self.draw(f, app, message), app, n)?;
                }
            }
            Modal::ChooseNote => {
                let app: &App = app;
                let notes = selected_notes(app);
                let chosen = match notes.len() {
                    0 => None,
                    1 => Some(0),
                    _ => {
                        let items: Vec<PickerItem<Note>> = notes
                            .iter()
                            .map(|n| PickerItem {
                                label: n.fields.title.clone(),
                                id: Some(n.id),
                                ..Default::default()
                            })
                            .collect();
                        let background = |f: &mut Frame| self.draw(f, app, message);
                        picker::single(terminal, background, "Notes", &items, 0)?
                    }
                };
                if let Some(i) = chosen {
                    note_popup::show(terminal, |f| self.draw(f, app, message), app, notes[i])?;
                }
            }
        }
        Ok(())
    }

    fn draw_keybar(&self, frame: &mut Frame, area: Rect, app: &App, message: &Message) {
        if self.focus == Focus::Notes {
            let hints = [("enter", "read"), ("j/k", "move"), ("esc", "back")];
            keybar::draw(frame, area, &hints, message);
            return;
        }
        // Short labels: everything must fit in 80 columns (j/k is obvious).
        let hints = [
            ("a", "add"),
            ("e", "edit"),
            ("space", "solved"),
            ("s", status_name(app.filter.selection.status)),
            ("f", "filter"),
            ("d", "delete"),
            ("q", "quit"),
        ];
        keybar::draw(frame, area, &hints, message);
    }
}

/// The notes of the selected problem (none if no problem is selected).
fn selected_notes(app: &App) -> Vec<&Note> {
    app.selected().map_or(Vec::new(), |p| app.notes_of(p.id))
}

/// Icon of the category a topic belongs to ("" if unknown or none).
fn topic_icon<'a>(app: &'a App, t: &Topic) -> &'a str {
    find(&app.categories, t.category_id)
        .and_then(|c| c.icon.as_deref())
        .unwrap_or("")
}

/// The platform's name in its own colour.
pub(super) fn platform_style(app: &App, platform_id: Id<Platform>) -> (String, Style) {
    match find(&app.platforms, platform_id) {
        Some(pl) => (
            pl.name.clone(),
            pl.color.map(|c| fg(rgb(c))).unwrap_or_default(),
        ),
        None => ("?".into(), Style::new()),
    }
}

fn platform_cell<'a>(app: &App, p: &Problem) -> Cell<'a> {
    let (name, style) = platform_style(app, p.fields.platform_id);
    Cell::from(fit(&name, PLATFORM_COLS)).style(style)
}

/// First topic with its category icon, then "+N" for the rest.
fn topics_cell<'a>(app: &App, p: &Problem, cols: usize) -> Cell<'a> {
    let Some(t) = p
        .fields
        .topic_ids
        .iter()
        .next()
        .and_then(|id| find(&app.topics, id))
    else {
        return Cell::from("—").style(fg(DIM));
    };
    let n = p.fields.topic_ids.len();
    let extra = if n > 1 {
        format!(" +{}", n - 1)
    } else {
        String::new()
    };
    let name_cols = cols.saturating_sub(3 + width(&extra));
    Cell::from(Line::from(vec![
        Span::styled(fit(topic_icon(app, t), 3), fg(ACCENT)),
        Span::styled(fit(&t.name, name_cols), fg(DIM)),
        Span::styled(extra, fg(DIM)),
    ]))
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let solved = app.problems.iter().filter(|p| p.fields.solved).count();
    let summary = format!(
        "{} · {} · {} shown · {} solved",
        app.filter.name,
        status_name(app.filter.selection.status),
        app.problems.len(),
        solved,
    );
    header::draw(frame, area, Screen::Problems, &summary);
}

fn draw_details(frame: &mut Frame, area: Rect, app: &App) {
    let block = rounded_box("Details", DIM).padding(Padding::new(2, 2, 1, 0));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(p) = app.selected() else { return };
    let w = usize::from(inner.width);

    let label = |text: &str| Span::styled(format!("{text:<10}"), fg(DIM));
    let (platform, platform_style) = platform_style(app, p.fields.platform_id);
    let contest = p.fields.contest_id.and_then(|id| find(&app.contests, id));

    let mut lines = vec![Line::styled(
        fit(&p.fields.name, w),
        Style::new().add_modifier(Modifier::BOLD),
    )];
    // The URL is shown whole: a long one takes several lines.
    let url_style = fg(DIM).add_modifier(Modifier::UNDERLINED);
    let url_lines = wrap_columns(&p.fields.url, w);
    if url_lines.is_empty() {
        lines.push(Line::raw("")); // no URL: keep the rows below in place
    }
    lines.extend(url_lines.into_iter().map(|l| Line::styled(l, url_style)));
    lines.extend([
        Line::raw(""),
        Line::from(vec![
            label("Platform"),
            Span::styled(platform, platform_style),
        ]),
        Line::from(vec![
            label("Contest"),
            match contest {
                Some(c) => Span::raw(format!("{} {}", c.fields.name, c.fields.year)),
                None => Span::styled("—", fg(DIM)),
            },
        ]),
        Line::from(vec![
            label("Status"),
            if p.fields.solved {
                Span::styled("✓ solved", fg(GREEN))
            } else {
                Span::styled("○ unsolved", fg(RED))
            },
        ]),
        Line::raw(""),
        Line::styled("Topics", fg(DIM)),
    ]);
    if p.fields.topic_ids.is_empty() {
        lines.push(Line::styled("  —", fg(DIM)));
    }
    for t in p
        .fields
        .topic_ids
        .iter()
        .filter_map(|id| find(&app.topics, id))
    {
        let category = find(&app.categories, t.category_id).map_or("", |c| c.name.as_str());
        lines.push(Line::from(vec![
            Span::raw("  "),
            Span::styled(fit(topic_icon(app, t), 3), fg(ACCENT)),
            Span::raw(t.name.clone()),
            Span::styled(format!("  {category}"), fg(DIM)),
        ]));
    }
    // Lines longer than the box are clipped; rows past the bottom too.
    frame.render_widget(Paragraph::new(lines), inner);
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyEvent;

    use super::*;
    use crate::db;
    use crate::model::{NoteFields, ProblemFields};
    use crate::ui::message::Kind;

    /// An app with three problems, listed as "Graph walk", "Two Sum"
    /// (solved, two topics) and "Zeta"; the cursor on the first.
    fn app() -> App {
        let mut app = App::new(db::open_in_memory().unwrap()).unwrap();
        let platform = app.platforms[0].id;
        let topics = [app.topics[0].id, app.topics[1].id];
        for (name, solved, topic_ids) in [
            ("Two Sum", true, topics.to_vec()),
            ("Graph walk", false, vec![]),
            ("Zeta", false, vec![topics[1]]),
        ] {
            let p = ProblemFields {
                url: format!("https://example.com/{name}"),
                solved,
                topic_ids: topic_ids.into_iter().collect(),
                ..ProblemFields::named(name, platform)
            };
            app.save_problem(None, &p).unwrap().fresh();
        }
        app.cursor = 0;
        app
    }

    /// Draw one frame on a fake 100x16 terminal and return its text.
    fn render(
        view: &mut ProblemsView,
        app: &App,
        message: &Message,
        cols: u16,
        rows: u16,
    ) -> String {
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

    /// What the main loop does with a key: clear the message, then apply it.
    fn press(view: &mut ProblemsView, app: &mut App, message: &mut Message, code: KeyCode) {
        message.clear();
        view.handle_key(app, message, KeyEvent::from(code));
    }

    #[test]
    fn draws_list_details_and_keybar() {
        let message = Message::default();
        let mut app = app();
        app.cursor = 1; // sorted by name: Graph walk, Two Sum, Zeta
        let screen = render(&mut ProblemsView::default(), &app, &message, 100, 16);
        println!("{screen}"); // visible with `cargo test -- --nocapture`

        assert!(screen.contains("◆ upsolvep"));
        assert!(screen.contains("Default · all · 3 shown · 1 solved"));
        assert!(screen.contains("╭─ Problems "));
        assert!(screen.contains(" ✓ Two Sum"));
        assert!(screen.contains("+1")); // Two Sum has two topics
        assert!(screen.contains("✓ solved")); // details of the selected one
        assert!(screen.contains("q quit"));
    }

    #[test]
    fn long_url_is_shown_whole_over_several_lines() {
        let message = Message::default();
        let mut app = app();
        let url = format!("https://example.com/{}/end", "x".repeat(70));
        let mut p = app.selected().unwrap().clone();
        p.fields.url = url.clone();
        app.save_problem(Some(p.id), &p.fields).unwrap().fresh();

        let screen = render(&mut ProblemsView::default(), &app, &message, 100, 16);
        println!("{screen}");
        // Details text is 34 columns wide here: the URL takes 3 lines, and
        // joining what is inside the box gives it back unchanged.
        let shown: String = screen
            .lines()
            .filter_map(|l| l.split('│').nth(3)) // the Details column
            .map(|l| l.trim())
            .filter(|l| l.starts_with("https://") || l.starts_with("xxx") || l.ends_with("/end"))
            .collect();
        assert_eq!(shown, url);
        assert!(
            screen.contains("Platform"),
            "the rows below are still shown"
        );
    }

    #[test]
    fn too_small_terminal() {
        let screen = render(
            &mut ProblemsView::default(),
            &app(),
            &Message::default(),
            60,
            10,
        );
        assert!(screen.starts_with("Terminal too small (min 80x14)"));
    }

    #[test]
    fn keys_move_toggle_and_quit() {
        let mut message = Message::default();
        let mut app = app();
        let mut view = ProblemsView::default();
        render(&mut view, &app, &message, 100, 16); // sets list_rows for PageDown

        press(&mut view, &mut app, &mut message, KeyCode::Char('G'));
        assert_eq!(app.selected().unwrap().fields.name, "Zeta");
        press(&mut view, &mut app, &mut message, KeyCode::Char('k'));
        assert_eq!(app.selected().unwrap().fields.name, "Two Sum");
        assert!(app.selected().unwrap().fields.solved);

        press(&mut view, &mut app, &mut message, KeyCode::Char(' '));
        assert!(!app.selected().unwrap().fields.solved);

        press(&mut view, &mut app, &mut message, KeyCode::Char('s'));
        assert_eq!(app.filter.selection.status, FilterStatus::Unsolved);

        // Ctrl-Q is not q.
        let ctrl_q = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
        assert_eq!(
            view.handle_key(&mut app, &mut message, ctrl_q),
            Outcome::Stay
        );
        let q = KeyEvent::from(KeyCode::Char('q'));
        assert_eq!(view.handle_key(&mut app, &mut message, q), Outcome::Quit);
    }

    #[test]
    fn d_asks_to_confirm_only_with_a_selection() {
        let mut message = Message::default();
        let mut app = app();
        let mut view = ProblemsView::default();
        let d = KeyEvent::from(KeyCode::Char('d'));
        assert_eq!(
            view.handle_key(&mut app, &mut message, d),
            Outcome::Open(Modal::ConfirmDelete)
        );
        assert_eq!(app.problems.len(), 3, "nothing deleted before the answer");

        let mut empty = App::new(db::open_in_memory().unwrap()).unwrap();
        assert_eq!(view.handle_key(&mut empty, &mut message, d), Outcome::Stay);
    }

    #[test]
    fn a_adds_and_e_edits_only_with_a_selection() {
        let mut message = Message::default();
        let mut app = app();
        let mut view = ProblemsView::default();
        let k = |c| KeyEvent::from(KeyCode::Char(c));
        assert_eq!(
            view.handle_key(&mut app, &mut message, k('a')),
            Outcome::Open(Modal::AddProblem)
        );
        assert_eq!(
            view.handle_key(&mut app, &mut message, k('e')),
            Outcome::Open(Modal::EditProblem)
        );
        let enter = KeyEvent::from(KeyCode::Enter);
        assert_eq!(
            view.handle_key(&mut app, &mut message, enter),
            Outcome::Open(Modal::EditProblem)
        );

        let mut empty = App::new(db::open_in_memory().unwrap()).unwrap();
        assert_eq!(
            view.handle_key(&mut empty, &mut message, k('a')),
            Outcome::Open(Modal::AddProblem)
        );
        assert_eq!(
            view.handle_key(&mut empty, &mut message, k('e')),
            Outcome::Stay
        );
    }

    #[test]
    fn message_shown_in_red_at_the_right() {
        let mut message = Message::default();
        let app = app();
        message.error("Cannot save: oops".into());
        let screen = render(&mut ProblemsView::default(), &app, &message, 100, 16);
        let last = screen.lines().last().unwrap();
        assert!(last.starts_with("  a add"));
        assert!(last.trim_end().ends_with("Cannot save: oops"));

        // A message too long for the room left by the hints is cut.
        message.error("x".repeat(60));
        let screen = render(&mut ProblemsView::default(), &app, &message, 100, 16);
        let last = screen.lines().last().unwrap();
        assert!(last.contains("q quit") && last.contains("x…"));
    }

    /// `app()` plus two notes on "Graph walk" (the first row) and one on
    /// nothing. Listed newest first: "BFS", "DFS".
    fn app_with_notes() -> App {
        let mut app = app();
        let graph_walk = app.selected().unwrap().id;
        for (title, ids) in [
            ("Unlinked", vec![]),
            ("DFS", vec![graph_walk]),
            ("BFS", vec![graph_walk]),
        ] {
            let n = NoteFields {
                title: title.into(),
                problem_ids: ids.into_iter().collect(),
                ..NoteFields::default()
            };
            app.save_note(None, &n).unwrap().fresh();
        }
        app
    }

    #[test]
    fn notes_panel_under_the_details() {
        let message = Message::default();
        let app = app_with_notes();
        let mut view = ProblemsView::default();
        let screen = render(&mut view, &app, &message, 100, 24);
        println!("{screen}");
        assert!(screen.contains("╭─ Notes (2) "));
        assert!(
            screen.contains("│  BFS") && screen.contains("│  DFS"),
            "no cursor yet"
        );
        assert!(!screen.contains("Unlinked"));
        assert!(screen.contains(" n focus ╯"), "how to get in");

        // Short terminal: no panel.
        let screen = render(&mut view, &app, &message, 100, 19);
        assert!(!screen.contains("Notes (2)"));
    }

    #[test]
    fn n_moves_into_the_panel_and_back() {
        let mut message = Message::default();
        let mut app = app_with_notes();
        let mut view = ProblemsView::default();
        render(&mut view, &app, &message, 100, 24);

        press(&mut view, &mut app, &mut message, KeyCode::Char('n'));
        assert_eq!(view.focus, Focus::Notes);
        let screen = render(&mut view, &app, &message, 100, 24);
        println!("{screen}");
        assert!(screen.contains("│▸ BFS"));
        assert!(screen.contains("enter read   j/k move   esc back"));

        // j/k move in the panel, not in the problem list.
        press(&mut view, &mut app, &mut message, KeyCode::Char('j'));
        press(&mut view, &mut app, &mut message, KeyCode::Char('j')); // already the last
        assert_eq!(app.cursor, 0);
        let dfs = app
            .notes
            .iter()
            .find(|n| n.fields.title == "DFS")
            .unwrap()
            .id;
        let enter = KeyEvent::from(KeyCode::Enter);
        assert_eq!(
            view.handle_key(&mut app, &mut message, enter),
            Outcome::Open(Modal::ViewNote(dfs))
        );

        // q backs out of the panel; it does not quit.
        let q = KeyEvent::from(KeyCode::Char('q'));
        assert_eq!(view.handle_key(&mut app, &mut message, q), Outcome::Stay);
        assert_eq!(view.focus, Focus::List);
        press(&mut view, &mut app, &mut message, KeyCode::Char('n'));
        press(&mut view, &mut app, &mut message, KeyCode::Esc);
        assert_eq!(view.focus, Focus::List);
    }

    #[test]
    fn n_without_notes_or_without_panel() {
        let mut message = Message::default();
        let mut app = app_with_notes();
        let mut view = ProblemsView::default();
        render(&mut view, &app, &message, 100, 24);

        app.cursor = 1; // Two Sum: no notes
        let n = KeyEvent::from(KeyCode::Char('n'));
        assert_eq!(view.handle_key(&mut app, &mut message, n), Outcome::Stay);
        assert_eq!(view.focus, Focus::List);
        assert_eq!(message.text(), "This problem has no notes");
        assert_eq!(message.kind(), Some(Kind::Info));

        // Panel hidden: n asks for the notes directly.
        app.cursor = 0;
        render(&mut view, &app, &message, 100, 16);
        assert_eq!(
            view.handle_key(&mut app, &mut message, n),
            Outcome::Open(Modal::ChooseNote)
        );
        assert_eq!(view.focus, Focus::List);
    }

    #[test]
    fn focus_returns_when_the_notes_are_gone() {
        let mut message = Message::default();
        let mut app = app_with_notes();
        let mut view = ProblemsView::default();
        render(&mut view, &app, &message, 100, 24);
        press(&mut view, &mut app, &mut message, KeyCode::Char('n'));
        while !app.notes.is_empty() {
            app.delete_selected_note().unwrap().fresh(); // as on the notes screen
        }
        press(&mut view, &mut app, &mut message, KeyCode::Char('j'));
        assert_eq!(view.focus, Focus::List);
        assert_eq!(app.cursor, 1, "j moved the problem list");
    }

    #[test]
    fn s_reports_a_filter_that_cannot_be_saved() {
        let mut message = Message::default();
        let mut app = app();
        // The active filter is gone: storing its status fails.
        app.filter.id = db::testing::unknown();
        let mut view = ProblemsView::default();
        press(&mut view, &mut app, &mut message, KeyCode::Char('s'));
        assert_eq!(app.filter.selection.status, FilterStatus::All);
        assert_eq!(
            message.text(),
            "Cannot save the filter: the filter no longer exists"
        );
    }

    #[test]
    fn space_reports_a_problem_that_cannot_be_updated() {
        let mut message = Message::default();
        let mut app = app();
        // Listed, but not stored (deleted behind the app's back).
        app.problems[0].id = db::testing::unknown();
        let mut view = ProblemsView::default();
        press(&mut view, &mut app, &mut message, KeyCode::Char(' '));
        assert_eq!(
            message.text(),
            "Cannot update the problem: the problem no longer exists"
        );
    }
}
