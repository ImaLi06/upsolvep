//! The main screen: header, problem list, details of the selected problem,
//! its notes and the key bar.
//!
//! The notes panel sits under the details when the terminal has at least
//! `NOTES_MIN_ROWS` rows. `n` moves the focus into it (j/k choose a note,
//! Enter reads it in a popup, Esc goes back); with the panel hidden, `n`
//! opens the notes directly.
//!
//! From `SPLIT_COLS` columns the list and the details are side by side.
//! Below that (a tmux split) they take the whole screen in turn: `l` shows
//! the details (and the notes panel, if there is room), Esc goes back to
//! the list. A narrow list drops its topic column.
//!
//! `t` hides the topics in the list and the details, so they do not give
//! away how to solve a problem; they show again on the next start.

mod keys;

use ratatui::crossterm::event::{KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{
    Block, BorderType, Cell, HighlightSpacing, List, ListItem, ListState, Paragraph, Row, Table,
    TableState,
};
use ratatui::{DefaultTerminal, Frame};

use crate::app::App;
use crate::error::Result;
use crate::model::{FilterStatus, Id, Note, Platform, Problem, Topic, find};
use crate::ui::keymap::{self, Hint};
use crate::ui::message::{self, Action, Message};
use crate::ui::render::text::{fit, width, wrap_columns};
use crate::ui::theme::{
    ACCENT, CURSOR, DIM, GREEN, ICON_COLS, LABEL_COLS, RED, RULE_H, SELECTED_BG, SOLVED_MARK,
    UNSOLVED_MARK, bold, fg, rgb, rounded_box,
};
use crate::ui::views::help::{self, Page};
use crate::ui::views::{filter_view, note_popup, popup, problem_form};
use crate::ui::widgets::frame::{BOX_PADDING, draw_too_small};
use crate::ui::widgets::picker::{self, PickerItem};
use crate::ui::widgets::{header, keybar};
use crate::ui::{MAIN_MIN_COLS, MAIN_MIN_ROWS, Outcome, Screen};
use keys::{DETAILS_KEYS, DetailsAction, LIST_KEYS, ListAction, PANEL_KEYS, PanelAction};

const PLATFORM_COLS: usize = 11;
/// Widest the topic column gets; it takes a third of the list up to this.
const TOPIC_MAX_COLS: usize = 24;
/// The topic column is shown in a list at least this wide (inside its
/// border): the list's width side by side at 80 columns. Narrower, the
/// names need the room more.
const TOPIC_LIST_COLS: usize = 46;
/// From this width the list and the details are shown side by side.
const SPLIT_COLS: u16 = 80;
/// Share of the width the problem list takes next to the details.
const LIST_PERCENT: u16 = 60;
/// The notes panel is shown from this many terminal rows; below, the
/// details need all the height.
const NOTES_MIN_ROWS: u16 = 20;
/// Height of the notes panel: 4 notes and the borders.
const NOTES_ROWS: u16 = 6;

/// The word shown for a status filter ("all", "unsolved", "solved").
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
    /// The keys for the part of the screen that has the focus.
    Help,
}

/// Which part of the screen gets the keys.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Focus {
    #[default]
    List,
    /// The details alone on a narrow screen.
    Details,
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
    /// The last frame was narrower than `SPLIT_COLS`: one pane at a time.
    narrow: bool,
    /// The topics are left out of the list and the details.
    topics_hidden: bool,
}

impl ProblemsView {
    /// Draw the problems screen, or a "too small" message below its
    /// minimum size.
    pub fn draw(&mut self, frame: &mut Frame, app: &App, message: &Message) {
        if draw_too_small(frame, (MAIN_MIN_COLS, MAIN_MIN_ROWS)) {
            return;
        }
        let area = frame.area();
        self.narrow = area.width < SPLIT_COLS;
        self.keep_focus_shown(app, area.height);

        let [header, body, bar] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(area);
        draw_header(frame, header, app);
        self.draw_keybar(frame, bar, app, message);
        if self.narrow {
            if self.focus == Focus::List {
                self.draw_list(frame, body, app);
            } else {
                self.draw_problem(frame, body, app);
            }
            return;
        }

        let [list, right] =
            Layout::horizontal([Constraint::Percentage(LIST_PERCENT), Constraint::Fill(1)])
                .areas(body);
        self.draw_list(frame, list, app);
        self.draw_problem(frame, right, app);
    }

    /// Move the focus to a part this frame shows: the screen may have been
    /// resized, or the selected problem or its notes may be gone. Also
    /// decides whether the notes panel is shown.
    fn keep_focus_shown(&mut self, app: &App, rows: u16) {
        if app.selected().is_none() {
            self.focus = Focus::List;
        }
        if !self.narrow && self.focus == Focus::Details {
            self.focus = Focus::List; // the details are beside the list now
        }
        let details_shown = !self.narrow || self.focus != Focus::List;
        // Without the panel, `n` opens the notes in a popup.
        self.notes_panel = details_shown && rows >= NOTES_MIN_ROWS;
        if self.focus == Focus::Notes && (!self.notes_panel || selected_notes(app).is_empty()) {
            self.focus = self.out_of_notes();
        }
    }

    /// Where the focus goes when it leaves the notes panel.
    fn out_of_notes(&self) -> Focus {
        if self.narrow {
            Focus::Details
        } else {
            Focus::List
        }
    }

    /// The details of the selected problem, with the notes panel under
    /// them when it is shown.
    fn draw_problem(&mut self, frame: &mut Frame, area: Rect, app: &App) {
        if self.notes_panel {
            let [details, notes] =
                Layout::vertical([Constraint::Fill(1), Constraint::Length(NOTES_ROWS)]).areas(area);
            draw_details(frame, details, app, self.topics_hidden);
            self.draw_notes(frame, notes, app);
        } else {
            draw_details(frame, area, app, self.topics_hidden);
        }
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
                Span::styled(RULE_H, fg(border)),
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

        if app.problems().is_empty() {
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
        // space between the last four. Hidden topics keep their column,
        // empty, so the name and platform do not move when `t` is pressed;
        // a narrow list has no topic column at all.
        let w = usize::from(inner.width);
        let topic_cols = if w >= TOPIC_LIST_COLS {
            (w / 3).min(TOPIC_MAX_COLS)
        } else {
            0
        };
        let has_topics = topic_cols > 0;
        // One width for both marks: theme tests keep them one column each.
        let mark_cols = 1 + width(SOLVED_MARK); // " ✓"
        let spaces = if has_topics { 3 } else { 2 };
        let name_cols =
            w.saturating_sub(width(CURSOR) + mark_cols + PLATFORM_COLS + topic_cols + spaces);
        let mut widths = vec![
            Constraint::Length(mark_cols as u16),
            Constraint::Length(name_cols as u16),
            Constraint::Length(PLATFORM_COLS as u16),
        ];
        if has_topics {
            widths.push(Constraint::Length(topic_cols as u16));
        }

        let rows = app.problems().iter().enumerate().map(|(i, p)| {
            let selected = i == app.cursor();
            let mark = if p.fields.solved {
                Cell::from(format!(" {SOLVED_MARK}")).style(bold(GREEN))
            } else {
                Cell::from(format!(" {UNSOLVED_MARK}")).style(fg(DIM))
            };
            let mut name_style = Style::new();
            if selected {
                name_style = name_style.add_modifier(Modifier::BOLD);
            }
            let name = Cell::from(fit(&p.fields.name, name_cols)).style(name_style);
            let mut cells = vec![mark, name, platform_cell(app, p)];
            if has_topics {
                cells.push(if self.topics_hidden {
                    Cell::default()
                } else {
                    topics_cell(app, p, topic_cols)
                });
            }
            Row::new(cells)
        });

        let table = Table::new(rows, widths)
            .column_spacing(1)
            .row_highlight_style(Style::new().bg(SELECTED_BG))
            // Space for the mark on every row, so columns never shift.
            .highlight_symbol(Span::styled(CURSOR, fg(ACCENT)))
            .highlight_spacing(HighlightSpacing::Always);
        self.table.select(Some(app.cursor()));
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
            self.focus = self.out_of_notes();
        }
        if self.focus == Focus::Details && app.selected().is_none() {
            self.focus = Focus::List;
        }
        match self.focus {
            Focus::Notes => return self.notes_key(app, key),
            Focus::Details => return self.details_key(app, message, key),
            Focus::List => {}
        }
        let Some(action) = keymap::action(LIST_KEYS, key.code) else {
            return Outcome::Stay;
        };
        let page = self.list_rows.saturating_sub(1).max(1) as isize;
        let len = app.problems().len() as isize;

        match action {
            // These need a selected problem.
            ListAction::Edit | ListAction::Delete | ListAction::Notes | ListAction::Details
                if app.selected().is_none() => {}
            // Side by side the details are already shown.
            ListAction::Details if !self.narrow => {}
            ListAction::Details => self.focus = Focus::Details,
            ListAction::Down => app.move_cursor(1),
            ListAction::Up => app.move_cursor(-1),
            ListAction::PageDown => app.move_cursor(page),
            ListAction::PageUp => app.move_cursor(-page),
            ListAction::First => app.move_cursor(-len),
            ListAction::Last => app.move_cursor(len),
            ListAction::ToggleSolved => {
                let result = app.toggle_solved();
                message::report(message, Action::UpdateProblem, result);
            }
            ListAction::CycleStatus => {
                let result = app.cycle_status();
                message::report(message, Action::SaveFilter, result);
            }
            ListAction::Quit => return Outcome::Quit,
            ListAction::Delete => return Outcome::Open(Modal::ConfirmDelete),
            ListAction::Add => return Outcome::Open(Modal::AddProblem),
            ListAction::Edit => return Outcome::Open(Modal::EditProblem),
            ListAction::Filter => return Outcome::Open(Modal::Filter),
            ListAction::ToggleTopics => self.topics_hidden = !self.topics_hidden,
            ListAction::Help => return Outcome::Open(Modal::Help),
            ListAction::Notes => return self.open_notes(app, message),
        }
        Outcome::Stay
    }

    /// Keys while the details take the narrow screen.
    fn details_key(
        &mut self,
        app: &mut App,
        message: &mut Message,
        key: KeyEvent,
    ) -> Outcome<Modal> {
        let Some(action) = keymap::action(DETAILS_KEYS, key.code) else {
            return Outcome::Stay;
        };
        match action {
            DetailsAction::Next => app.move_cursor(1),
            DetailsAction::Previous => app.move_cursor(-1),
            DetailsAction::Edit => return Outcome::Open(Modal::EditProblem),
            DetailsAction::ToggleSolved => {
                let result = app.toggle_solved();
                message::report(message, Action::UpdateProblem, result);
            }
            DetailsAction::Notes => return self.open_notes(app, message),
            DetailsAction::Delete => return Outcome::Open(Modal::ConfirmDelete),
            DetailsAction::ToggleTopics => self.topics_hidden = !self.topics_hidden,
            DetailsAction::Back => self.focus = Focus::List,
            DetailsAction::Help => return Outcome::Open(Modal::Help),
        }
        Outcome::Stay
    }

    /// `n`: into the notes panel, or the notes in a popup when the panel
    /// is not shown. A problem must be selected.
    fn open_notes(&mut self, app: &App, message: &mut Message) -> Outcome<Modal> {
        if selected_notes(app).is_empty() {
            message.info("This problem has no notes".into());
        } else if self.notes_panel {
            self.focus = Focus::Notes;
            self.notes.select(Some(0));
        } else {
            return Outcome::Open(Modal::ChooseNote);
        }
        Outcome::Stay
    }

    /// Keys while the notes panel has the focus.
    fn notes_key(&mut self, app: &App, key: KeyEvent) -> Outcome<Modal> {
        let Some(action) = keymap::action(PANEL_KEYS, key.code) else {
            return Outcome::Stay;
        };
        let notes = selected_notes(app);
        let last = notes.len() - 1; // not empty: see handle_key
        let row = self.notes.selected().unwrap_or(0).min(last);
        let to = |row: usize| Some(row.min(last));
        match action {
            PanelAction::Down => self.notes.select(to(row + 1)),
            PanelAction::Up => self.notes.select(to(row.saturating_sub(1))),
            PanelAction::First => self.notes.select(Some(0)),
            PanelAction::Last => self.notes.select(Some(last)),
            PanelAction::Read => return Outcome::Open(Modal::ViewNote(notes[row].id)),
            PanelAction::Back => self.focus = self.out_of_notes(),
            PanelAction::Help => return Outcome::Open(Modal::Help),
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
                if let Some(n) = app.notes().iter().find(|n| n.id == id) {
                    note_popup::show(terminal, |f| self.draw(f, app, message), app, n)?;
                }
            }
            Modal::Help => {
                let page = self.help_page();
                let app: &App = app;
                help::show(terminal, |f| self.draw(f, app, message), &page)?;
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

    /// The help for the part of the screen that has the focus.
    fn help_page(&self) -> Page {
        let min = (MAIN_MIN_COLS, MAIN_MIN_ROWS);
        match self.focus {
            Focus::List => Page::new("Problems", keymap::help_rows(LIST_KEYS), min),
            Focus::Details => Page::new("Problem details", keymap::help_rows(DETAILS_KEYS), min),
            Focus::Notes => Page::new("Notes panel", keymap::help_rows(PANEL_KEYS), min),
        }
    }

    fn draw_keybar(&self, frame: &mut Frame, area: Rect, app: &App, message: &Message) {
        let hints: Vec<Hint> = match self.focus {
            Focus::Notes => keymap::hints(PANEL_KEYS).map(|(_, h)| h).collect(),
            Focus::Details => keymap::hints(DETAILS_KEYS).map(|(_, h)| h).collect(),
            Focus::List => self.list_hints(app),
        };
        keybar::draw(frame, area, &hints, message);
    }

    /// The list's hints: the status shown now, and `l details` only when
    /// the details are not beside the list.
    fn list_hints(&self, app: &App) -> Vec<Hint> {
        let status = status_name(app.filter().selection.status);
        keymap::hints(LIST_KEYS)
            .filter(|(action, _)| self.narrow || *action != ListAction::Details)
            .map(|(action, (key, label))| match action {
                ListAction::CycleStatus => (key, status),
                _ => (key, label),
            })
            .collect()
    }
}

/// The notes of the selected problem (none if no problem is selected).
fn selected_notes(app: &App) -> Vec<&Note> {
    app.selected().map_or(Vec::new(), |p| app.notes_of(p.id))
}

/// Icon of the category a topic belongs to ("" if unknown or none).
fn topic_icon<'a>(app: &'a App, t: &Topic) -> &'a str {
    find(app.categories(), t.category_id)
        .and_then(|c| c.icon.as_deref())
        .unwrap_or("")
}

/// The platform's name in its own colour.
pub(super) fn platform_style(app: &App, platform_id: Id<Platform>) -> (String, Style) {
    match find(app.platforms(), platform_id) {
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
        .and_then(|id| find(app.topics(), id))
    else {
        return Cell::from("—").style(fg(DIM));
    };
    let n = p.fields.topic_ids.len();
    let extra = if n > 1 {
        format!(" +{}", n - 1)
    } else {
        String::new()
    };
    let name_cols = cols.saturating_sub(ICON_COLS + width(&extra));
    Cell::from(Line::from(vec![
        Span::styled(fit(topic_icon(app, t), ICON_COLS), fg(ACCENT)),
        Span::styled(fit(&t.name, name_cols), fg(DIM)),
        Span::styled(extra, fg(DIM)),
    ]))
}

fn draw_header(frame: &mut Frame, area: Rect, app: &App) {
    let solved = app.problems().iter().filter(|p| p.fields.solved).count();
    let summary = format!(
        "{} · {} · {} shown · {} solved",
        app.filter().name,
        status_name(app.filter().selection.status),
        app.problems().len(),
        solved,
    );
    header::draw(frame, area, Screen::Problems, &summary);
}

/// Details of the selected problem; with `topics_hidden`, the Topics
/// heading stays but its list does not.
fn draw_details(frame: &mut Frame, area: Rect, app: &App, topics_hidden: bool) {
    let block = rounded_box("Details", DIM).padding(BOX_PADDING);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let Some(p) = app.selected() else { return };
    let w = usize::from(inner.width);

    let label = |text: &str| Span::styled(format!("{text:<LABEL_COLS$}"), fg(DIM));
    let (platform, platform_style) = platform_style(app, p.fields.platform_id);
    let contest = p.fields.contest_id.and_then(|id| find(app.contests(), id));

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
                Span::styled(format!("{SOLVED_MARK} solved"), fg(GREEN))
            } else {
                Span::styled(format!("{UNSOLVED_MARK} unsolved"), fg(RED))
            },
        ]),
        Line::raw(""),
        Line::styled("Topics", fg(DIM)),
    ]);
    if topics_hidden {
        lines.push(Line::styled("  hidden", fg(DIM)));
    } else {
        lines.extend(topic_lines(app, p));
    }
    // Lines longer than the box are clipped; rows past the bottom too.
    frame.render_widget(Paragraph::new(lines), inner);
}

/// One line per topic of `p` (icon, name, category), or "—" if it has none.
fn topic_lines(app: &App, p: &Problem) -> Vec<Line<'static>> {
    if p.fields.topic_ids.is_empty() {
        return vec![Line::styled("  —", fg(DIM))];
    }
    p.fields
        .topic_ids
        .iter()
        .filter_map(|id| find(app.topics(), id))
        .map(|t| {
            let category = find(app.categories(), t.category_id).map_or("", |c| c.name.as_str());
            Line::from(vec![
                Span::raw("  "),
                Span::styled(fit(topic_icon(app, t), ICON_COLS), fg(ACCENT)),
                Span::raw(t.name.clone()),
                Span::styled(format!("  {category}"), fg(DIM)),
            ])
        })
        .collect()
}

#[cfg(test)]
mod tests;
