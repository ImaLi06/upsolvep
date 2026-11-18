//! The main screen: header, problem list, details of the selected problem
//! and the key bar.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Cell, HighlightSpacing, Padding, Paragraph, Row, Table, TableState};
use ratatui::{DefaultTerminal, Frame};

use super::keybar::keybar;
use super::text::{fit, width, wrap_columns};
use super::theme::{ACCENT, CURSOR, DIM, GREEN, RED, SELECTED_BG, bold, fg, rgb, rounded_box};
use super::{filter_view, is_ctrl_c, popup, problem_form};
use crate::app::App;
use crate::error::Result;
use crate::model::{FilterStatus, Problem, Topic, find};

const MIN_COLS: u16 = 80;
const MIN_ROWS: u16 = 14;

const PLATFORM_COLS: usize = 11;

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
}

/// State of the screen that is not app state.
#[derive(Default)]
pub struct ProblemsView {
    /// Selected row and scroll offset of the list. ratatui moves the
    /// offset so the selected row stays visible.
    table: TableState,
    /// Rows the list showed in the last frame, for PageUp / PageDown.
    list_rows: usize,
}

impl ProblemsView {
    pub fn draw(&mut self, frame: &mut Frame, app: &App) {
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
        let [list, details] =
            Layout::horizontal([Constraint::Percentage(60), Constraint::Fill(1)]).areas(body);

        draw_header(frame, header, app);
        self.draw_list(frame, list, app);
        draw_details(frame, details, app);
        draw_keybar(frame, bar, app);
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
            let mark = if p.solved {
                Cell::from(" ✓").style(bold(GREEN))
            } else {
                Cell::from(" ○").style(fg(DIM))
            };
            let mut name_style = Style::new();
            if selected {
                name_style = name_style.add_modifier(Modifier::BOLD);
            }
            let name = Cell::from(fit(&p.name, name_cols)).style(name_style);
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

    /// Apply a key: either directly through `app`, or by returning the
    /// modal to open (see `open`).
    pub fn handle_key(&mut self, app: &mut App, key: KeyEvent) -> Option<Modal> {
        if is_ctrl_c(key) {
            app.quit = true;
            return None;
        }
        if key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return None; // no other Ctrl / Alt shortcuts on this screen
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
            KeyCode::Char(' ') => app.toggle_solved(),
            KeyCode::Char('s') => app.cycle_status(),
            KeyCode::Char('q') => app.quit = true,
            KeyCode::Char('d') if app.selected().is_some() => return Some(Modal::ConfirmDelete),
            KeyCode::Char('a') => return Some(Modal::AddProblem),
            KeyCode::Char('e') | KeyCode::Enter if app.selected().is_some() => {
                return Some(Modal::EditProblem);
            }
            // TEMPORARY: the filter popup comes in step 5d.
            KeyCode::Char('f') => return Some(Modal::Filter),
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
                let Some(p) = app.selected() else {
                    return Ok(());
                };
                let question = format!("Delete \"{}\"?", p.name);
                // The closure borrows app only while the popup draws.
                let yes =
                    popup::confirm(terminal, |f| self.draw(f, app), "Delete problem", &question)?;
                if yes {
                    app.delete_selected();
                }
            }
            Modal::AddProblem => {
                problem_form::run(terminal, self, app, None)?;
            }
            Modal::EditProblem => {
                // A copy: the form edits it, the list stays as it is.
                let existing = app.selected().cloned();
                if existing.is_some() {
                    problem_form::run(terminal, self, app, existing)?;
                }
            }
            Modal::Filter => filter_view::run(terminal, self, app)?,
        }
        Ok(())
    }
}

/// Icon of the category a topic belongs to ("" if unknown or none).
fn topic_icon<'a>(app: &'a App, t: &Topic) -> &'a str {
    find(&app.categories, t.category_id)
        .and_then(|c| c.icon.as_deref())
        .unwrap_or("")
}

/// The platform's name in its own colour.
pub(super) fn platform_style(app: &App, platform_id: i64) -> (String, Style) {
    match find(&app.platforms, platform_id) {
        Some(pl) => (
            pl.name.clone(),
            pl.color.map(|c| fg(rgb(c))).unwrap_or_default(),
        ),
        None => ("?".into(), Style::new()),
    }
}

fn platform_cell<'a>(app: &App, p: &Problem) -> Cell<'a> {
    let (name, style) = platform_style(app, p.platform_id);
    Cell::from(fit(&name, PLATFORM_COLS)).style(style)
}

/// First topic with its category icon, then "+N" for the rest.
fn topics_cell<'a>(app: &App, p: &Problem, cols: usize) -> Cell<'a> {
    let Some(t) = p
        .topic_ids
        .iter()
        .next()
        .and_then(|id| find(&app.topics, id))
    else {
        return Cell::from("—").style(fg(DIM));
    };
    let n = p.topic_ids.len();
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
    let solved = app.problems.iter().filter(|p| p.solved).count();
    let summary = format!(
        "{} · {} · {} shown · {} solved  ",
        app.filter.name.as_deref().unwrap_or("filter"),
        status_name(app.filter.status),
        app.problems.len(),
        solved,
    );
    frame.render_widget(Line::styled("  ◆ upsolvep", bold(ACCENT)), area);
    frame.render_widget(Line::styled(summary, fg(DIM)).right_aligned(), area);
}

fn draw_details(frame: &mut Frame, area: Rect, app: &App) {
    let block = rounded_box("Details", DIM).padding(Padding::new(2, 2, 1, 0));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(p) = app.selected() else { return };
    let w = usize::from(inner.width);

    let label = |text: &str| Span::styled(format!("{text:<10}"), fg(DIM));
    let (platform, platform_style) = platform_style(app, p.platform_id);
    let contest = p.contest_id.and_then(|id| find(&app.contests, id));

    let mut lines = vec![Line::styled(
        fit(&p.name, w),
        Style::new().add_modifier(Modifier::BOLD),
    )];
    // The URL is shown whole: a long one takes several lines.
    let url_style = fg(DIM).add_modifier(Modifier::UNDERLINED);
    let url_lines = wrap_columns(&p.url, w);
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
                Some(c) => Span::raw(format!("{} {}", c.name, c.year)),
                None => Span::styled("—", fg(DIM)),
            },
        ]),
        Line::from(vec![
            label("Status"),
            if p.solved {
                Span::styled("✓ solved", fg(GREEN))
            } else {
                Span::styled("○ unsolved", fg(RED))
            },
        ]),
        Line::raw(""),
        Line::styled("Topics", fg(DIM)),
    ]);
    if p.topic_ids.is_empty() {
        lines.push(Line::styled("  —", fg(DIM)));
    }
    for t in p.topic_ids.iter().filter_map(|id| find(&app.topics, id)) {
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

fn draw_keybar(frame: &mut Frame, area: Rect, app: &App) {
    // Short labels: everything must fit in 80 columns (j/k is obvious).
    let hints = [
        ("a", "add"),
        ("e", "edit"),
        ("space", "solved"),
        ("s", status_name(app.filter.status)),
        ("f", "filter"),
        ("d", "delete"),
        ("q", "quit"),
    ];
    let cols = usize::from(area.width);
    let (line, end) = keybar(&hints, cols);
    frame.render_widget(line, area);

    if !app.message.is_empty() {
        // Errors, right-aligned in red, never over the hints.
        let x = cols.saturating_sub(width(&app.message) + 2).max(end);
        let msg = fit(&app.message, cols.saturating_sub(x + 1));
        let msg_area = Rect {
            x: area.x + x as u16,
            width: area.width.saturating_sub(x as u16),
            ..area
        };
        frame.render_widget(Line::styled(msg, bold(RED)), msg_area);
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::crossterm::event::KeyEvent;

    use super::*;
    use crate::db;
    use crate::model::Problem;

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
            let p = Problem {
                name: name.into(),
                url: format!("https://example.com/{name}"),
                platform_id: platform,
                solved,
                topic_ids: topic_ids.into_iter().collect(),
                ..Problem::default()
            };
            assert!(app.save_problem(&p));
        }
        app.cursor = 0;
        app
    }

    /// Draw one frame on a fake 100x16 terminal and return its text.
    fn render(view: &mut ProblemsView, app: &App, cols: u16, rows: u16) -> String {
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

    fn press(view: &mut ProblemsView, app: &mut App, code: KeyCode) {
        app.message.clear();
        view.handle_key(app, KeyEvent::from(code));
    }

    #[test]
    fn draws_list_details_and_keybar() {
        let mut app = app();
        app.cursor = 1; // sorted by name: Graph walk, Two Sum, Zeta
        let screen = render(&mut ProblemsView::default(), &app, 100, 16);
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
        let mut app = app();
        let url = format!("https://example.com/{}/end", "x".repeat(70));
        let mut p = app.selected().unwrap().clone();
        p.url = url.clone();
        assert!(app.save_problem(&p));

        let screen = render(&mut ProblemsView::default(), &app, 100, 16);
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
        let screen = render(&mut ProblemsView::default(), &app(), 60, 10);
        assert!(screen.starts_with("Terminal too small (min 80x14)"));
    }

    #[test]
    fn keys_move_toggle_and_quit() {
        let mut app = app();
        let mut view = ProblemsView::default();
        render(&mut view, &app, 100, 16); // sets list_rows for PageDown

        press(&mut view, &mut app, KeyCode::Char('G'));
        assert_eq!(app.selected().unwrap().name, "Zeta");
        press(&mut view, &mut app, KeyCode::Char('k'));
        assert_eq!(app.selected().unwrap().name, "Two Sum");
        assert!(app.selected().unwrap().solved);

        press(&mut view, &mut app, KeyCode::Char(' '));
        assert!(!app.selected().unwrap().solved);

        press(&mut view, &mut app, KeyCode::Char('s'));
        assert_eq!(app.filter.status, FilterStatus::Unsolved);

        // Ctrl-Q is not q.
        let ctrl_q = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
        assert_eq!(view.handle_key(&mut app, ctrl_q), None);
        assert!(!app.quit);
        press(&mut view, &mut app, KeyCode::Char('q'));
        assert!(app.quit);

        app.quit = false;
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(view.handle_key(&mut app, ctrl_c), None);
        assert!(app.quit);
    }

    #[test]
    fn d_asks_to_confirm_only_with_a_selection() {
        let mut app = app();
        let mut view = ProblemsView::default();
        let d = KeyEvent::from(KeyCode::Char('d'));
        assert_eq!(view.handle_key(&mut app, d), Some(Modal::ConfirmDelete));
        assert_eq!(app.problems.len(), 3, "nothing deleted before the answer");

        let mut empty = App::new(db::open_in_memory().unwrap()).unwrap();
        assert_eq!(view.handle_key(&mut empty, d), None);
    }

    #[test]
    fn a_adds_and_e_edits_only_with_a_selection() {
        let mut app = app();
        let mut view = ProblemsView::default();
        let k = |c| KeyEvent::from(KeyCode::Char(c));
        assert_eq!(view.handle_key(&mut app, k('a')), Some(Modal::AddProblem));
        assert_eq!(view.handle_key(&mut app, k('e')), Some(Modal::EditProblem));
        let enter = KeyEvent::from(KeyCode::Enter);
        assert_eq!(view.handle_key(&mut app, enter), Some(Modal::EditProblem));

        let mut empty = App::new(db::open_in_memory().unwrap()).unwrap();
        assert_eq!(view.handle_key(&mut empty, k('a')), Some(Modal::AddProblem));
        assert_eq!(view.handle_key(&mut empty, k('e')), None);
    }

    #[test]
    fn message_shown_in_red_at_the_right() {
        let mut app = app();
        app.message = "Cannot save: oops".into();
        let screen = render(&mut ProblemsView::default(), &app, 100, 16);
        let last = screen.lines().last().unwrap();
        assert!(last.starts_with("  a add"));
        assert!(last.trim_end().ends_with("Cannot save: oops"));

        // A message too long for the room left by the hints is cut.
        app.message = "x".repeat(60);
        let screen = render(&mut ProblemsView::default(), &app, 100, 16);
        let last = screen.lines().last().unwrap();
        assert!(last.contains("q quit") && last.contains("x…"));
    }
}
