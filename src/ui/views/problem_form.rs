//! Add or edit a problem in a popup form (modal), plus the small form on top
//! of it that creates a contest.
//!
//! Fields: Name, URL (text), Platform (←/→ or Enter), Contest (Enter: pick
//! one, none, or create a new one), Topics (Enter: tick several), Status
//! (space). Tab / ↑↓ move between fields, Ctrl-S saves. Esc closes; with
//! unsaved changes it first asks whether to save them, so the form also
//! works where Ctrl-S never arrives (some terminal multiplexers take it).
//! The contest form does the same when something was typed.

use std::ops::RangeInclusive;

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::{Line, Span};
use ratatui::{DefaultTerminal, Frame};

use crate::app::App;
use crate::error::{Error, Result};
use crate::model::{Contest, ContestFields, Id, IdSet, Platform, Problem, ProblemFields, find};
use crate::ui::message::{self, Action, Message};
use crate::ui::render::text::fit;
use crate::ui::theme::{
    ACCENT, DIM, GREEN, RED, SOLVED_MARK, UNSOLVED_MARK, bold, fg, message_style,
};
use crate::ui::views::popup::{self, Unsaved};
use crate::ui::views::problems_view::{ProblemsView, platform_style};
use crate::ui::widgets::frame::{draw_too_small, hints, popup_box};
use crate::ui::widgets::picker::{self, PickerItem};
use crate::ui::widgets::text_input::TextInput;
use crate::ui::{POPUP_MIN, is_cancel, read_key};

const FORM_WIDTH: u16 = 76;
const FORM_HEIGHT: u16 = 14;
/// Columns of the "New contest" box opened from the form.
const CONTEST_WIDTH: u16 = 56;
/// Rows of the "New contest" box; see `CONTEST_WIDTH`.
const CONTEST_HEIGHT: u16 = 10;
/// Years a contest can have: whole numbers, at most four digits.
const YEARS: RangeInclusive<i32> = 1..=9999;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Name,
    Url,
    Platform,
    Contest,
    Topics,
    Status,
}

impl Field {
    const ALL: [Field; 6] = [
        Field::Name,
        Field::Url,
        Field::Platform,
        Field::Contest,
        Field::Topics,
        Field::Status,
    ];

    fn label(self) -> &'static str {
        match self {
            Field::Name => "Name",
            Field::Url => "URL",
            Field::Platform => "Platform",
            Field::Contest => "Contest",
            Field::Topics => "Topics",
            Field::Status => "Status",
        }
    }

    /// Shown next to the focused field: how to change it.
    fn pick_hint(self) -> Option<&'static str> {
        match self {
            Field::Platform => Some("(←/→)"),
            Field::Contest | Field::Topics => Some("(enter)"),
            Field::Status => Some("(space)"),
            Field::Name | Field::Url => None,
        }
    }

    /// The next field, wrapping around (`step` = 1 or -1).
    fn step(self, step: isize) -> Field {
        let n = Self::ALL.len() as isize;
        Self::ALL[(self as isize + step).rem_euclid(n) as usize]
    }
}

/// What a key did to the form.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Stay,
    Close {
        saved: bool,
    },
    /// Open a picker: it needs the terminal, so the loop does it.
    Pick(Pick),
    /// Closing with unsaved changes: ask first.
    AskUnsaved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Platform,
    Contest,
    Topics,
}

/// The fields of a new problem: empty, on the platform of the selected
/// problem, else on the first one.
fn new_problem(app: &App) -> ProblemFields {
    let platform_id = app
        .selected()
        .map(|s| s.fields.platform_id)
        .or(app.platforms().first().map(|pl| pl.id))
        .expect("the seed always adds platforms, and they cannot be deleted");
    ProblemFields {
        name: String::new(),
        url: String::new(),
        platform_id,
        contest_id: None,
        solved: false,
        topic_ids: IdSet::new(),
    }
}

/// Run the form over the main screen. `existing`: `None` for a new
/// problem, otherwise a copy to edit (the app is not touched until it is
/// saved). Returns true if the problem was saved.
pub fn run(
    terminal: &mut DefaultTerminal,
    view: &mut ProblemsView,
    app: &mut App,
    message: &mut Message,
    existing: Option<Problem>,
) -> Result<bool> {
    let mut form = ProblemForm::new(app, existing);
    loop {
        terminal.draw(|f| {
            view.draw(f, app, message); // the main screen stays underneath
            form.draw(f, app, message);
        })?;
        let Some(key) = read_key()? else { continue };
        message.clear();
        match form.handle_key(app, message, key) {
            Step::Stay => {}
            Step::Close { saved } => return Ok(saved),
            Step::Pick(what) => form.pick(terminal, view, app, message, what)?,
            Step::AskUnsaved => {
                let background = |f: &mut Frame| {
                    view.draw(f, app, message);
                    form.draw(f, app, message);
                };
                match popup::unsaved(terminal, background)? {
                    Unsaved::Save => {
                        if form.save(app, message) {
                            return Ok(true);
                        }
                        // Not saved (empty name...): the message says why.
                    }
                    Unsaved::Discard => return Ok(false),
                    Unsaved::Keep => {}
                }
            }
        }
    }
}

struct ProblemForm {
    /// The problem being edited; `None` for a new one.
    id: Option<Id<Problem>>,
    /// The fields as they were opened, compared with the edited ones to find
    /// changes.
    original: ProblemFields,
    /// The edited copy. Name and URL live in their inputs until saved.
    p: ProblemFields,
    name: TextInput,
    url: TextInput,
    field: Field,
}

impl ProblemForm {
    fn new(app: &App, existing: Option<Problem>) -> Self {
        let (id, p) = match existing {
            Some(p) => (Some(p.id), p.fields),
            None => (None, new_problem(app)),
        };
        ProblemForm {
            id,
            name: TextInput::new(&p.name),
            url: TextInput::new(&p.url),
            original: p.clone(),
            p,
            field: Field::Name,
        }
    }

    /// The fields differ from how they were opened.
    fn changed(&self) -> bool {
        let edited = ProblemFields {
            name: self.name.text(),
            url: self.url.text(),
            ..self.p.clone()
        };
        edited != self.original
    }

    fn handle_key(&mut self, app: &mut App, message: &mut Message, key: KeyEvent) -> Step {
        if is_cancel(key) {
            return if self.changed() {
                Step::AskUnsaved
            } else {
                Step::Close { saved: false }
            };
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        // Ctrl / Alt with Tab or an arrow: not a move (see `field_key`).
        let plain = !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT);
        match key.code {
            KeyCode::Char('s') if ctrl => {
                if self.save(app, message) {
                    return Step::Close { saved: true };
                }
            }
            KeyCode::Tab | KeyCode::Down if plain => self.field = self.field.step(1),
            KeyCode::BackTab | KeyCode::Up if plain => self.field = self.field.step(-1),
            _ => return self.field_key(app, key),
        }
        Step::Stay
    }

    /// A key for the focused field. Only the text fields take Ctrl / Alt
    /// keys (Ctrl-A, Ctrl-U, ...); the others ignore them.
    fn field_key(&mut self, app: &App, key: KeyEvent) -> Step {
        let is_text = matches!(self.field, Field::Name | Field::Url);
        if !is_text
            && key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Step::Stay;
        }
        let enter = key.code == KeyCode::Enter;
        let enter_or_space = enter || key.code == KeyCode::Char(' ');
        match self.field {
            Field::Name | Field::Url if enter => self.field = self.field.step(1),
            Field::Name => {
                self.name.handle_key(key);
            }
            Field::Url => {
                self.url.handle_key(key);
            }
            Field::Platform => match key.code {
                KeyCode::Left | KeyCode::Char('h') => self.cycle_platform(app, -1),
                KeyCode::Right | KeyCode::Char('l') => self.cycle_platform(app, 1),
                _ if enter_or_space => return Step::Pick(Pick::Platform),
                _ => {}
            },
            Field::Contest if enter_or_space => return Step::Pick(Pick::Contest),
            Field::Topics if enter_or_space => return Step::Pick(Pick::Topics),
            Field::Status if enter_or_space => self.p.solved = !self.p.solved,
            Field::Contest | Field::Topics | Field::Status => {}
        }
        Step::Stay
    }

    /// Store the problem. On error the message says why and the form keeps
    /// the input.
    fn save(&mut self, app: &mut App, message: &mut Message) -> bool {
        self.p.name = self.name.text();
        self.p.url = self.url.text();
        let result = app.save_problem(self.id, &self.p);
        // The schema rejects an empty name: show the field to fix.
        if matches!(result, Err(Error::EmptyField { .. })) {
            self.field = Field::Name;
        }
        let Some(saved) = message::report(message, Action::SaveProblem, result) else {
            return false;
        };
        if saved.hidden {
            message.info("Saved, but the active filter hides it".into());
        }
        true
    }

    /// Index of the current platform in the catalog (0 if not found).
    fn platform_index(&self, app: &App) -> usize {
        app.platforms()
            .iter()
            .position(|pl| pl.id == self.p.platform_id)
            .unwrap_or(0)
    }

    /// Previous (-1) or next (1) platform, wrapping around.
    fn cycle_platform(&mut self, app: &App, step: isize) {
        let n = app.platforms().len() as isize;
        if n == 0 {
            return;
        }
        let i = (self.platform_index(app) as isize + step).rem_euclid(n);
        self.p.platform_id = app.platforms()[i as usize].id;
    }

    /// Open a picker over the form and store what was chosen.
    fn pick(
        &mut self,
        terminal: &mut DefaultTerminal,
        view: &mut ProblemsView,
        app: &mut App,
        message: &mut Message,
        what: Pick,
    ) -> Result<()> {
        match what {
            Pick::Platform => {
                let items: Vec<PickerItem<Platform>> = app
                    .platforms()
                    .iter()
                    .map(|pl| PickerItem {
                        label: pl.name.clone(),
                        id: Some(pl.id),
                        color: pl.color,
                        ..Default::default()
                    })
                    .collect();
                let initial = self.platform_index(app);
                let background = |f: &mut Frame| {
                    view.draw(f, app, message);
                    self.draw(f, app, message);
                };
                let chosen = picker::single(terminal, background, "Platform", &items, initial)?;
                if let Some(id) = chosen.and_then(|i| items[i].id) {
                    self.p.platform_id = id;
                }
            }

            Pick::Contest => {
                // Entry 0: no contest; 1: create one; then every contest.
                let mut items = vec![
                    PickerItem {
                        label: "— none —".into(),
                        ..Default::default()
                    },
                    PickerItem {
                        label: "+ new contest…".into(),
                        ..Default::default()
                    },
                ];
                items.extend(app.contests().iter().map(|c| PickerItem {
                    label: format!("{} {}", c.fields.name, c.fields.year),
                    id: Some(c.id),
                    ..Default::default()
                }));
                let initial = self
                    .p
                    .contest_id
                    .and_then(|id| app.contests().iter().position(|c| c.id == id))
                    .map_or(0, |i| i + 2);
                let background = |f: &mut Frame| {
                    view.draw(f, app, message);
                    self.draw(f, app, message);
                };
                match picker::single(terminal, background, "Contest", &items, initial)? {
                    None => {}
                    Some(0) => self.p.contest_id = None,
                    Some(1) => {
                        // The contest form changes the app (it creates the
                        // contest), so its background gets the app as an
                        // argument instead of keeping a borrow of it.
                        let background = |f: &mut Frame, app: &App, message: &Message| {
                            view.draw(f, app, message);
                            self.draw(f, app, message);
                        };
                        if let Some(id) = new_contest(terminal, background, app, message)? {
                            self.p.contest_id = Some(id);
                        }
                    }
                    Some(i) => self.p.contest_id = items[i].id,
                }
            }

            Pick::Topics => {
                let items = picker::topic_items(app.categories(), app.topics());
                // Copied first: the background closure below borrows the
                // whole form (to redraw it), so `self.p.topic_ids` cannot be
                // lent to the picker at the same time.
                let checked = self.p.topic_ids.clone();
                let background = |f: &mut Frame| {
                    view.draw(f, app, message);
                    self.draw(f, app, message);
                };
                if let Some(ids) = picker::multi(terminal, background, "Topics", &items, &checked)?
                {
                    self.p.topic_ids = ids;
                }
            }
        }
        Ok(())
    }

    fn draw(&mut self, frame: &mut Frame, app: &App, message: &Message) {
        if draw_too_small(frame, POPUP_MIN) {
            return;
        }
        let width = frame.area().width.saturating_sub(8).min(FORM_WIDTH);
        let title = if self.id.is_none() {
            "New problem"
        } else {
            "Edit problem"
        };
        let inner = popup_box(frame, FORM_HEIGHT, width, ACCENT, title);

        let value_x = inner.x + 12;
        // The value, then the pick hint ("(←/→)") on its right.
        let value_cols = width.saturating_sub(27);
        for (i, field) in Field::ALL.into_iter().enumerate() {
            let focused = field == self.field;
            let y = inner.y + i as u16;
            let (marker, label_style) = if focused {
                (Span::styled("›", bold(ACCENT)), bold(ACCENT))
            } else {
                (Span::raw(" "), fg(DIM))
            };
            let label = Line::from(vec![
                marker,
                Span::raw(" "),
                Span::styled(field.label(), label_style),
            ]);
            frame.render_widget(
                label,
                Rect {
                    y,
                    height: 1,
                    ..inner
                },
            );

            let value_area = Rect {
                x: value_x,
                y,
                width: value_cols,
                height: 1,
            };
            self.draw_value(frame, app, field, value_area, focused);

            if let (true, Some(hint)) = (focused, field.pick_hint()) {
                let x = value_x + value_cols + 1;
                let area = Rect {
                    x,
                    y,
                    width: inner.right().saturating_sub(x),
                    height: 1,
                };
                frame.render_widget(Line::styled(hint, fg(DIM)), area);
            }
        }

        let bottom = |offset: u16| Rect {
            y: inner.y + FORM_HEIGHT - offset,
            height: 1,
            ..inner
        };
        if let Some(kind) = message.kind() {
            let msg = fit(message.text(), usize::from(inner.width));
            frame.render_widget(Line::styled(msg, message_style(kind)), bottom(5));
        }
        let keys = hints(&[
            ("tab", "next", ACCENT),
            ("enter", "pick", ACCENT),
            ("^s", "save", ACCENT),
            ("esc", "close", ACCENT),
        ]);
        frame.render_widget(keys, bottom(4));
    }

    fn draw_value(
        &mut self,
        frame: &mut Frame,
        app: &App,
        field: Field,
        area: Rect,
        focused: bool,
    ) {
        let cols = usize::from(area.width);
        let line = match field {
            Field::Name => return self.name.render(frame, area, Style::new(), focused),
            Field::Url => return self.url.render(frame, area, Style::new(), focused),
            Field::Platform => {
                let (name, style) = platform_style(app, self.p.platform_id);
                let text = if focused {
                    format!("‹ {name} ›")
                } else {
                    name
                };
                Line::styled(fit(&text, cols), style)
            }
            Field::Contest => match self.p.contest_id.and_then(|id| find(app.contests(), id)) {
                Some(c) => Line::raw(fit(&format!("{} {}", c.fields.name, c.fields.year), cols)),
                None => Line::styled("—", fg(DIM)),
            },
            Field::Topics => {
                let names: Vec<&str> = self
                    .p
                    .topic_ids
                    .iter()
                    .filter_map(|id| find(app.topics(), id))
                    .map(|t| t.name.as_str())
                    .collect();
                if names.is_empty() {
                    Line::styled("—", fg(DIM))
                } else {
                    Line::raw(fit(&names.join(", "), cols))
                }
            }
            Field::Status if self.p.solved => {
                Line::styled(format!("{SOLVED_MARK} solved"), fg(GREEN))
            }
            Field::Status => Line::styled(format!("{UNSOLVED_MARK} unsolved"), fg(RED)),
        };
        frame.render_widget(line, area);
    }
}

/* ---- New contest (small form over the problem form) ----------------- */

const CONTEST_LABELS: [&str; 3] = ["Name", "Year", "URL"];
const C_NAME: usize = 0;
const C_YEAR: usize = 1;
const C_URL: usize = 2;

/// Run the new-contest form. Returns the new contest's id, or `None` if
/// cancelled.
fn new_contest(
    terminal: &mut DefaultTerminal,
    mut background: impl FnMut(&mut Frame, &App, &Message),
    app: &mut App,
    message: &mut Message,
) -> Result<Option<Id<Contest>>> {
    let mut form = ContestForm::default();
    loop {
        terminal.draw(|f| {
            background(f, app, message);
            form.draw(f, message);
        })?;
        let Some(key) = read_key()? else { continue };
        message.clear();
        match form.handle_key(app, message, key) {
            ContestStep::Stay => {}
            ContestStep::Done(created) => return Ok(created),
            ContestStep::AskUnsaved => {
                let answer = popup::unsaved(terminal, |f| {
                    background(f, app, message);
                    form.draw(f, message);
                })?;
                match answer {
                    Unsaved::Save => {
                        if let ContestStep::Done(created) = form.save(app, message) {
                            return Ok(created);
                        }
                        // Not saved (bad year...): the message says why.
                    }
                    Unsaved::Discard => return Ok(None),
                    Unsaved::Keep => {}
                }
            }
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ContestStep {
    Stay,
    /// The new contest's id, or `None` if cancelled.
    Done(Option<Id<Contest>>),
    /// Closing with something typed: ask first.
    AskUnsaved,
}

#[derive(Default)]
struct ContestForm {
    fields: [TextInput; 3],
    field: usize,
}

impl ContestForm {
    /// Something was typed: the form always starts empty.
    fn changed(&self) -> bool {
        self.fields.iter().any(|f| !f.text().is_empty())
    }

    fn handle_key(&mut self, app: &mut App, message: &mut Message, key: KeyEvent) -> ContestStep {
        if is_cancel(key) {
            return if self.changed() {
                ContestStep::AskUnsaved
            } else {
                ContestStep::Done(None)
            };
        }
        let ctrl = key.modifiers.contains(KeyModifiers::CONTROL);
        let last = self.field == C_URL;
        match key.code {
            KeyCode::Char('s') if ctrl => return self.save(app, message),
            KeyCode::Enter if last => return self.save(app, message),
            KeyCode::Tab | KeyCode::Down | KeyCode::Enter => self.field = (self.field + 1) % 3,
            KeyCode::BackTab | KeyCode::Up => self.field = (self.field + 2) % 3,
            _ => {
                self.fields[self.field].handle_key(key);
            }
        }
        ContestStep::Stay
    }

    fn save(&mut self, app: &mut App, message: &mut Message) -> ContestStep {
        let name = self.fields[C_NAME].text();
        let Some(year) = parse_year(&self.fields[C_YEAR].text()) else {
            message.error("The year must be a number like 2024".into());
            self.field = C_YEAR;
            return ContestStep::Stay;
        };
        let url = self.fields[C_URL].text();
        let contest = ContestFields {
            name,
            year,
            url: (!url.is_empty()).then_some(url), // empty: no official page
        };
        let result = app.create_contest(&contest);
        // The schema rejects an empty name: show the field to fix.
        if matches!(result, Err(Error::EmptyField { .. })) {
            self.field = C_NAME;
        }
        match message::report(message, Action::CreateContest, result) {
            Some(id) => ContestStep::Done(Some(id)),
            None => ContestStep::Stay, // the message says why
        }
    }

    fn draw(&mut self, frame: &mut Frame, message: &Message) {
        let inner = popup_box(frame, CONTEST_HEIGHT, CONTEST_WIDTH, ACCENT, "New contest");
        for (i, label) in CONTEST_LABELS.into_iter().enumerate() {
            let focused = i == self.field;
            let y = inner.y + i as u16;
            let style = if focused { bold(ACCENT) } else { fg(DIM) };
            frame.render_widget(
                Line::styled(label, style),
                Rect {
                    y,
                    height: 1,
                    ..inner
                },
            );
            let area = Rect {
                x: inner.x + 7,
                y,
                width: inner.width.saturating_sub(7),
                height: 1,
            };
            self.fields[i].render(frame, area, Style::new(), focused);
        }
        let row = |offset: u16| Rect {
            y: inner.y + offset,
            height: 1,
            ..inner
        };
        if let Some(kind) = message.kind() {
            let msg = fit(message.text(), usize::from(inner.width));
            frame.render_widget(Line::styled(msg, message_style(kind)), row(5));
        }
        let keys = "tab next   ^s / enter save   esc close";
        frame.render_widget(Line::styled(keys, fg(DIM)), row(6));
    }
}

/// A year like "2024": a whole number from 1 to 9999.
fn parse_year(s: &str) -> Option<i32> {
    s.parse().ok().filter(|y| YEARS.contains(y))
}

#[cfg(test)]
mod tests;
