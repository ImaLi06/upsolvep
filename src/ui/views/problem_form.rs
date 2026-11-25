//! Add or edit a problem in a popup form (modal), plus the small form on top
//! of it that creates a contest.
//!
//! Fields: Name, URL (text), Platform (←/→ or Enter), Contest (Enter: pick
//! one, none, or create a new one), Topics (Enter: tick several), Status
//! (space). Tab / ↑↓ move between fields, Ctrl-S saves, Esc cancels.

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
use crate::ui::theme::{ACCENT, DIM, GREEN, RED, bold, fg, message_style};
use crate::ui::views::problems_view::{ProblemsView, platform_style};
use crate::ui::widgets::frame::{hints, popup_box};
use crate::ui::widgets::picker::{self, PickerItem};
use crate::ui::widgets::text_input::TextInput;
use crate::ui::{is_cancel, read_key};

const FORM_WIDTH: u16 = 76;
const FORM_HEIGHT: u16 = 14;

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
        .or(app.platforms.first().map(|pl| pl.id))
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
        }
    }
}

struct ProblemForm {
    /// The problem being edited; `None` for a new one.
    id: Option<Id<Problem>>,
    /// The edited copy.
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
            p,
            field: Field::Name,
        }
    }

    fn handle_key(&mut self, app: &mut App, message: &mut Message, key: KeyEvent) -> Step {
        if is_cancel(key) {
            return Step::Close { saved: false };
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
        app.platforms
            .iter()
            .position(|pl| pl.id == self.p.platform_id)
            .unwrap_or(0)
    }

    /// Previous (-1) or next (1) platform, wrapping around.
    fn cycle_platform(&mut self, app: &App, step: isize) {
        let n = app.platforms.len() as isize;
        if n == 0 {
            return;
        }
        let i = (self.platform_index(app) as isize + step).rem_euclid(n);
        self.p.platform_id = app.platforms[i as usize].id;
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
                    .platforms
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
                items.extend(app.contests.iter().map(|c| PickerItem {
                    label: format!("{} {}", c.fields.name, c.fields.year),
                    id: Some(c.id),
                    ..Default::default()
                }));
                let initial = self
                    .p
                    .contest_id
                    .and_then(|id| app.contests.iter().position(|c| c.id == id))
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
                let items = picker::topic_items(&app.categories, &app.topics);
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
        let screen = frame.area();
        if screen.width < 80 || screen.height < 14 {
            return; // the main screen already says "too small"
        }
        let width = (screen.width - 8).min(FORM_WIDTH);
        let title = if self.id.is_none() {
            "New problem"
        } else {
            "Edit problem"
        };
        let inner = popup_box(frame, FORM_HEIGHT, width, ACCENT, title);

        let value_x = inner.x + 12;
        let value_cols = width - 27;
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
            ("esc", "cancel", ACCENT),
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
            Field::Contest => match self.p.contest_id.and_then(|id| find(&app.contests, id)) {
                Some(c) => Line::raw(fit(&format!("{} {}", c.fields.name, c.fields.year), cols)),
                None => Line::styled("—", fg(DIM)),
            },
            Field::Topics => {
                let names: Vec<&str> = self
                    .p
                    .topic_ids
                    .iter()
                    .filter_map(|id| find(&app.topics, id))
                    .map(|t| t.name.as_str())
                    .collect();
                if names.is_empty() {
                    Line::styled("—", fg(DIM))
                } else {
                    Line::raw(fit(&names.join(", "), cols))
                }
            }
            Field::Status if self.p.solved => Line::styled("✓ solved", fg(GREEN)),
            Field::Status => Line::styled("○ unsolved", fg(RED)),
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
        if let ContestStep::Done(created) = form.handle_key(app, message, key) {
            return Ok(created);
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
enum ContestStep {
    Stay,
    /// The new contest's id, or `None` if cancelled.
    Done(Option<Id<Contest>>),
}

#[derive(Default)]
struct ContestForm {
    fields: [TextInput; 3],
    field: usize,
}

impl ContestForm {
    fn handle_key(&mut self, app: &mut App, message: &mut Message, key: KeyEvent) -> ContestStep {
        if is_cancel(key) {
            return ContestStep::Done(None);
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
        let inner = popup_box(frame, 10, 56, ACCENT, "New contest");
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
        let keys = "tab next   ^s / enter save   esc cancel";
        frame.render_widget(Line::styled(keys, fg(DIM)), row(6));
    }
}

/// A year like "2024": a whole number from 1 to 9999.
fn parse_year(s: &str) -> Option<i32> {
    s.parse().ok().filter(|y| (1..=9999).contains(y))
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::db;
    use crate::ui::message::Kind;

    fn app() -> App {
        App::new(db::open_in_memory().unwrap()).unwrap()
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::from(code)
    }

    fn ctrl_s() -> KeyEvent {
        KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL)
    }

    fn type_text(form: &mut ProblemForm, app: &mut App, message: &mut Message, s: &str) {
        for c in s.chars() {
            assert_eq!(
                form.handle_key(app, message, key(KeyCode::Char(c))),
                Step::Stay
            );
        }
    }

    #[test]
    fn fields_wrap_around() {
        assert_eq!(Field::Name.step(1), Field::Url);
        assert_eq!(Field::Status.step(1), Field::Name);
        assert_eq!(Field::Name.step(-1), Field::Status);
    }

    #[test]
    fn new_problem_typed_and_saved() {
        let mut message = Message::default();
        let mut app = app();
        let mut form = ProblemForm::new(&app, None);
        assert_eq!(form.p.platform_id, app.platforms[0].id);

        type_text(&mut form, &mut app, &mut message, "Two sums"); // 's' is typed, not saved
        assert_eq!(
            form.handle_key(&mut app, &mut message, key(KeyCode::Enter)),
            Step::Stay
        );
        assert_eq!(form.field, Field::Url);
        type_text(&mut form, &mut app, &mut message, "https://x.y/1");

        assert_eq!(
            form.handle_key(&mut app, &mut message, ctrl_s()),
            Step::Close { saved: true }
        );
        let saved = app.selected().unwrap();
        assert_eq!(
            (saved.fields.name.as_str(), saved.fields.url.as_str()),
            ("Two sums", "https://x.y/1")
        );
    }

    #[test]
    fn new_problem_takes_the_selected_platform() {
        let mut app = app();
        let last = app.platforms.last().unwrap().id;
        assert_ne!(last, app.platforms[0].id, "the seed has two platforms");
        app.save_problem(None, &ProblemFields::named("A", last))
            .unwrap()
            .fresh();

        let form = ProblemForm::new(&app, None);
        assert_eq!(form.p.platform_id, last);
        assert_eq!(form.id, None);
    }

    #[test]
    fn empty_name_is_not_saved() {
        let mut message = Message::default();
        let mut app = app();
        let mut form = ProblemForm::new(&app, None);
        form.field = Field::Status;
        assert_eq!(
            form.handle_key(&mut app, &mut message, ctrl_s()),
            Step::Stay
        );
        assert_eq!(
            message.text(),
            "Cannot save the problem: the problem name is empty"
        );
        assert_eq!(message.kind(), Some(Kind::Error));
        assert_eq!(form.field, Field::Name, "focus goes to the name");
        assert!(app.problems.is_empty());
    }

    #[test]
    fn edit_keeps_the_id() {
        let mut message = Message::default();
        let mut app = app();
        let mut form = ProblemForm::new(&app, None);
        type_text(&mut form, &mut app, &mut message, "Old");
        form.handle_key(&mut app, &mut message, ctrl_s());
        let existing = app.selected().cloned();
        let id = existing.as_ref().unwrap().id;

        let mut form = ProblemForm::new(&app, existing);
        type_text(&mut form, &mut app, &mut message, " name");
        form.field = Field::Status;
        form.handle_key(&mut app, &mut message, key(KeyCode::Char(' ')));
        assert_eq!(
            form.handle_key(&mut app, &mut message, ctrl_s()),
            Step::Close { saved: true }
        );

        assert_eq!(app.problems.len(), 1);
        let p = &app.problems[0];
        assert_eq!(
            (p.id, p.fields.name.as_str(), p.fields.solved),
            (id, "Old name", true)
        );
    }

    #[test]
    fn failed_save_keeps_the_form_and_says_why() {
        let mut message = Message::default();
        let mut app = app();
        let gone = Problem {
            id: db::testing::unknown(),
            fields: ProblemFields::named("Gone", app.platforms[0].id),
        };
        let mut form = ProblemForm::new(&app, Some(gone));
        type_text(&mut form, &mut app, &mut message, " edited");
        assert_eq!(
            form.handle_key(&mut app, &mut message, ctrl_s()),
            Step::Stay
        );
        assert_eq!(
            message.text(),
            "Cannot save the problem: the problem no longer exists"
        );
        assert_eq!(form.name.text(), "Gone edited", "the input is kept");
    }

    #[test]
    fn saved_but_hidden_says_so() {
        let mut message = Message::default();
        let mut app = app();
        app.cycle_status().unwrap().fresh(); // unsolved only
        let mut form = ProblemForm::new(&app, None);
        type_text(&mut form, &mut app, &mut message, "Done");
        form.field = Field::Status;
        form.handle_key(&mut app, &mut message, key(KeyCode::Char(' '))); // solved
        assert_eq!(
            form.handle_key(&mut app, &mut message, ctrl_s()),
            Step::Close { saved: true }
        );
        assert_eq!(message.text(), "Saved, but the active filter hides it");
        assert_eq!(message.kind(), Some(Kind::Info));
    }

    #[test]
    fn platform_cycles_and_pickers_are_requested() {
        let mut message = Message::default();
        let mut app = app();
        let n = app.platforms.len();
        let mut form = ProblemForm::new(&app, None);
        form.field = Field::Platform;

        form.handle_key(&mut app, &mut message, key(KeyCode::Char('h'))); // first -> last
        assert_eq!(form.p.platform_id, app.platforms[n - 1].id);
        form.handle_key(&mut app, &mut message, key(KeyCode::Right)); // last -> first
        assert_eq!(form.p.platform_id, app.platforms[0].id);

        let enter = key(KeyCode::Enter);
        assert_eq!(
            form.handle_key(&mut app, &mut message, enter),
            Step::Pick(Pick::Platform)
        );
        form.field = Field::Contest;
        assert_eq!(
            form.handle_key(&mut app, &mut message, enter),
            Step::Pick(Pick::Contest)
        );
        form.field = Field::Topics;
        assert_eq!(
            form.handle_key(&mut app, &mut message, key(KeyCode::Char(' '))),
            Step::Pick(Pick::Topics)
        );
        assert_eq!(
            form.handle_key(&mut app, &mut message, key(KeyCode::Esc)),
            Step::Close { saved: false }
        );
    }

    #[test]
    fn ctrl_and_alt_keys_do_nothing_outside_text_fields() {
        let mut message = Message::default();
        let mut app = app();
        let mut form = ProblemForm::new(&app, None);
        let platform = form.p.platform_id;
        form.field = Field::Platform;
        for m in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
            for c in ['h', 'l', ' '] {
                let k = KeyEvent::new(KeyCode::Char(c), m);
                assert_eq!(form.handle_key(&mut app, &mut message, k), Step::Stay);
            }
        }
        assert_eq!(form.p.platform_id, platform, "not cycled");
        form.field = Field::Status;
        let ctrl_space = KeyEvent::new(KeyCode::Char(' '), KeyModifiers::CONTROL);
        form.handle_key(&mut app, &mut message, ctrl_space);
        assert!(!form.p.solved, "not toggled");
        let ctrl_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL);
        for field in [Field::Contest, Field::Topics] {
            form.field = field;
            assert_eq!(
                form.handle_key(&mut app, &mut message, ctrl_enter),
                Step::Stay
            );
        }
        let ctrl_down = KeyEvent::new(KeyCode::Down, KeyModifiers::CONTROL);
        form.handle_key(&mut app, &mut message, ctrl_down);
        assert_eq!(form.field, Field::Topics, "not a move");

        // The text fields still take them: Ctrl-U clears the line.
        form.field = Field::Name;
        type_text(&mut form, &mut app, &mut message, "Two Sum");
        let ctrl_u = KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL);
        form.handle_key(&mut app, &mut message, ctrl_u);
        assert_eq!(form.name.text(), "");
    }

    #[test]
    fn contest_form_validates_and_creates() {
        let mut message = Message::default();
        let mut app = app();
        let mut form = ContestForm::default();
        form.fields[C_YEAR] = TextInput::new("2024");
        form.field = C_YEAR;
        assert_eq!(
            form.handle_key(&mut app, &mut message, ctrl_s()),
            ContestStep::Stay
        );
        assert_eq!(
            message.text(),
            "Cannot create the contest: the contest name is empty"
        );
        assert_eq!(message.kind(), Some(Kind::Error));
        assert_eq!(form.field, C_NAME, "focus goes to the name");
        assert!(app.contests.is_empty());

        for c in "ICPC".chars() {
            form.handle_key(&mut app, &mut message, key(KeyCode::Char(c)));
        }
        form.handle_key(&mut app, &mut message, key(KeyCode::Enter)); // next: year
        form.fields[C_YEAR] = TextInput::default();
        for c in "20x4".chars() {
            form.handle_key(&mut app, &mut message, key(KeyCode::Char(c)));
        }
        assert_eq!(
            form.handle_key(&mut app, &mut message, ctrl_s()),
            ContestStep::Stay
        );
        assert_eq!(message.text(), "The year must be a number like 2024");
        assert_eq!(message.kind(), Some(Kind::Error));
        assert_eq!(form.field, C_YEAR);

        form.fields[C_YEAR] = TextInput::new("2024");
        form.field = C_URL;
        let ContestStep::Done(Some(id)) =
            form.handle_key(&mut app, &mut message, key(KeyCode::Enter))
        else {
            panic!("Enter on the last field saves");
        };
        let created = find(&app.contests, id).unwrap();
        assert_eq!(
            (
                created.fields.name.as_str(),
                created.fields.year,
                &created.fields.url
            ),
            ("ICPC", 2024, &None)
        );

        // The same name and year again: the form stays open and says why.
        form.field = C_URL;
        assert_eq!(
            form.handle_key(&mut app, &mut message, key(KeyCode::Enter)),
            ContestStep::Stay
        );
        assert_eq!(
            message.text(),
            "Cannot create the contest: a contest with that name and year already exists"
        );
        assert_eq!(app.contests.len(), 1);
    }

    #[test]
    fn year_parsing() {
        assert_eq!(parse_year("2024"), Some(2024));
        for bad in ["", "0", "10000", "-5", "20x4", " 2024"] {
            assert_eq!(parse_year(bad), None, "{bad:?}");
        }
    }

    /// Draw `form` on a fake 100x24 terminal and return its text.
    fn draw(form: &mut ProblemForm, app: &App, message: &Message) -> String {
        let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
        terminal.draw(|f| form.draw(f, app, message)).unwrap();
        let buf = terminal.backend().buffer();
        let screen: Vec<String> = (0..24)
            .map(|y| (0..100).map(|x| buf[(x, y)].symbol()).collect())
            .collect();
        let text = screen.join("\n");
        println!("{text}");
        text
    }

    #[test]
    fn edit_form_says_edit() {
        let message = Message::default();
        let mut app = app();
        let platform = app.platforms[0].id;
        app.save_problem(None, &ProblemFields::named("A", platform))
            .unwrap()
            .fresh();
        let mut form = ProblemForm::new(&app, app.selected().cloned());
        assert!(draw(&mut form, &app, &message).contains("╭─ Edit problem "));
    }

    #[test]
    fn draws_fields_hints_and_message() {
        let app = app();
        let mut message = Message::default();
        message.error("Some error".into());
        let mut form = ProblemForm::new(&app, None);
        form.field = Field::Platform;
        let text = draw(&mut form, &app, &message);

        assert!(text.contains("╭─ New problem "));
        assert!(text.contains("› Platform  ‹ AOJ ›"));
        assert!(text.contains("(←/→)"));
        assert!(text.contains("  Status    ○ unsolved"));
        assert!(text.contains("Some error"));
        assert!(text.contains("tab next   enter pick   ^s save   esc cancel"));
    }
}
