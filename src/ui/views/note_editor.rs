//! The note editor: a full screen with the title, the links (topics and
//! problems) and the body (Markdown) below them.
//!
//! Ctrl-S saves. Esc closes; with unsaved changes it first asks whether to
//! save them, so the editor also works where Ctrl-S never arrives (some
//! terminal multiplexers take it).
//!
//! From `SPLIT_COLS` columns the body has a live preview at its right (the
//! Markdown rendered); F2 hides it. Narrower, F2 switches the body between
//! editing and the preview.
//!
//!   ╭─ New note ─────────────────────────────╮
//!   │ › Title     Segment tree               │
//!   │   Topics    Segment tree               │
//!   │   Problems  Static Range Minimum Q…    │
//!   │ ────────────────────────────────────── │
//!   │ # Lazy propagation                     │
//!   ╰────────────────────────────────────────╯
//!     enter next   ^s save   esc close
//!
//! Ctrl-E opens the body in the user's editor (`$VISUAL`, `$EDITOR`) and
//! takes back what it saves. In this screen Ctrl-E does not move to the end
//! of the line: End does.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Padding, Paragraph};
use ratatui::{DefaultTerminal, Frame};
use ratatui_textarea::{CursorMove, TextArea, WrapMode};

use crate::app::App;
use crate::error::{Error, Result};
use crate::model::{Id, IdSet, Note, NoteFields, Problem, Topic, find};
use crate::ui::message::{self, Action, Message};
use crate::ui::render::markdown;
use crate::ui::render::text::fit;
use crate::ui::theme::{ACCENT, DIM, RED, bold, fg, rounded_box};
use crate::ui::views::popup::{self, Unsaved};
use crate::ui::widgets::picker::{self, PickerItem};
use crate::ui::widgets::text_input::TextInput;
use crate::ui::widgets::{header, keybar};
use crate::ui::{Screen, external, is_cancel, read_key};

const MIN_COLS: u16 = 40;
const MIN_ROWS: u16 = 10;
/// From this width the preview sits next to the body.
const SPLIT_COLS: u16 = 120;
/// Width of the field labels ("Problems  ").
const LABEL_COLS: usize = 10;

/// Edit a note on its own screen until it is saved or closed. `existing`:
/// `None` for a new note, otherwise a copy to edit (the app is not touched
/// until it is saved). Returns true if the note was saved.
pub fn run(
    terminal: &mut DefaultTerminal,
    app: &mut App,
    message: &mut Message,
    existing: Option<Note>,
) -> Result<bool> {
    let mut editor = NoteEditor::new(existing);
    loop {
        terminal.draw(|f| editor.draw(f, app, message))?;
        let Some(key) = read_key()? else { continue };
        message.clear();
        match editor.handle_key(app, message, key) {
            Step::Stay => {}
            Step::Close { saved } => return Ok(saved),
            Step::Pick(links) => editor.pick(terminal, app, message, links)?,
            Step::External => match external::edit(terminal, &editor.body_text())? {
                Ok(text) => editor.set_body(&text),
                Err(text) => message.error(text),
            },
            Step::AskUnsaved => match popup::unsaved(terminal, |f| editor.draw(f, app, message))? {
                Unsaved::Save => {
                    if editor.save(app, message) {
                        return Ok(true);
                    }
                    // Not saved (empty title...): the message says why.
                }
                Unsaved::Discard => return Ok(false),
                Unsaved::Keep => {}
            },
        }
    }
}

/// The fields, in the order Tab / Shift-Tab go through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Title,
    Topics,
    Problems,
    Body,
}

impl Focus {
    const ORDER: [Focus; 4] = [Focus::Title, Focus::Topics, Focus::Problems, Focus::Body];

    /// The next (`step` 1) or previous (-1) field, stopping at the ends.
    fn step(self, step: isize) -> Focus {
        let i = Focus::ORDER.iter().position(|&f| f == self).unwrap_or(0);
        Focus::ORDER[i.saturating_add_signed(step).min(Focus::ORDER.len() - 1)]
    }
}

/// The links a picker can edit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Links {
    Topics,
    Problems,
}

/// What the loop must do after a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Stay,
    Close {
        saved: bool,
    },
    /// Open the picker for these links (it needs the terminal).
    Pick(Links),
    /// Edit the body in the user's editor (it needs the terminal).
    External,
    /// Closing with unsaved changes: ask first.
    AskUnsaved,
}

struct NoteEditor {
    /// The note being edited; `None` for a new one.
    id: Option<Id<Note>>,
    /// The fields as they were opened, compared with the edited ones to find
    /// changes.
    original: NoteFields,
    title: TextInput,
    topic_ids: IdSet<Topic>,
    problem_ids: IdSet<Problem>,
    body: TextArea<'static>,
    focus: Focus,
    /// F2 was pressed (an odd number of times): the preview shows when it
    /// would not, and the other way round.
    preview_toggled: bool,
    /// The last frame was at least `SPLIT_COLS` wide.
    wide: bool,
    /// Narrow preview: first row shown, and the largest useful value.
    preview_scroll: usize,
    preview_max: usize,
}

impl NoteEditor {
    fn new(existing: Option<Note>) -> Self {
        let (id, original) = match existing {
            Some(n) => (Some(n.id), n.fields),
            None => (None, NoteFields::default()),
        };
        let body = body_area(&original.body);
        // A new note starts on the title; an existing one on the body.
        let focus = if id.is_none() {
            Focus::Title
        } else {
            Focus::Body
        };
        NoteEditor {
            id,
            title: TextInput::new(&original.title),
            topic_ids: original.topic_ids.clone(),
            problem_ids: original.problem_ids.clone(),
            body,
            focus,
            original,
            preview_toggled: false,
            wide: false,
            preview_scroll: 0,
            preview_max: 0,
        }
    }

    /// Wide: the preview next to the body, unless hidden with F2.
    fn side_preview(&self) -> bool {
        self.wide && !self.preview_toggled
    }

    /// Narrow and F2 pressed: the preview instead of the body.
    fn only_preview(&self) -> bool {
        !self.wide && self.preview_toggled
    }

    /// Replace the body (edited in the user's editor), the cursor kept on
    /// its line if the text still has it. Unchanged text: nothing happens
    /// (the undo history is kept).
    fn set_body(&mut self, text: &str) {
        if text == self.body_text() {
            return;
        }
        let row = self.body.cursor().0;
        self.body = body_area(text);
        let last = self.body.lines().len().saturating_sub(1);
        let row = u16::try_from(row.min(last)).unwrap_or(u16::MAX);
        self.body.move_cursor(CursorMove::Jump(row, 0));
    }

    fn body_text(&self) -> String {
        self.body.lines().join("\n")
    }

    fn changed(&self) -> bool {
        self.title.text() != self.original.title
            || self.topic_ids != self.original.topic_ids
            || self.problem_ids != self.original.problem_ids
            || self.body_text() != self.original.body
    }

    /// The fields to store, as edited.
    fn fields(&self) -> NoteFields {
        NoteFields {
            title: self.title.text().trim().to_string(),
            body: self.body_text(),
            topic_ids: self.topic_ids.clone(),
            problem_ids: self.problem_ids.clone(),
        }
    }

    /// Store the note. On error the message says why and the editor keeps
    /// the text.
    fn save(&mut self, app: &mut App, message: &mut Message) -> bool {
        let result = app.save_note(self.id, &self.fields());
        // The schema rejects an empty title: show the field to fix.
        if matches!(result, Err(Error::EmptyField { .. })) {
            self.focus = Focus::Title;
        }
        message::report(message, Action::SaveNote, result).is_some()
    }

    fn handle_key(&mut self, app: &mut App, message: &mut Message, key: KeyEvent) -> Step {
        if is_cancel(key) {
            return if self.changed() {
                Step::AskUnsaved
            } else {
                Step::Close { saved: false }
            };
        }
        if key.code == KeyCode::Char('s') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return if self.save(app, message) {
                Step::Close { saved: true }
            } else {
                Step::Stay
            };
        }
        if key.code == KeyCode::Char('e') && key.modifiers.contains(KeyModifiers::CONTROL) {
            return Step::External;
        }
        if key.code == KeyCode::F(2) {
            self.preview_toggled = !self.preview_toggled;
            self.preview_scroll = 0;
            return Step::Stay;
        }
        // Only the text fields (title, body) take other Ctrl / Alt keys.
        let is_text = match self.focus {
            Focus::Title => true,
            Focus::Body => !self.only_preview(), // hidden body: keys scroll
            Focus::Topics | Focus::Problems => false,
        };
        if !is_text
            && key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            return Step::Stay;
        }
        if self.focus == Focus::Body && self.only_preview() {
            // The body is hidden: keys scroll the preview, they never edit.
            let scroll = |s: &mut Self, d: isize| {
                s.preview_scroll = s.preview_scroll.saturating_add_signed(d).min(s.preview_max);
            };
            match key.code {
                KeyCode::Char('j') | KeyCode::Down => scroll(self, 1),
                KeyCode::Char('k') | KeyCode::Up => scroll(self, -1),
                KeyCode::PageDown => scroll(self, 10),
                KeyCode::PageUp => scroll(self, -10),
                KeyCode::Char('g') | KeyCode::Home => self.preview_scroll = 0,
                KeyCode::Char('G') | KeyCode::End => self.preview_scroll = self.preview_max,
                KeyCode::BackTab => self.focus = Focus::Problems,
                _ => {}
            }
            return Step::Stay;
        }
        match self.focus {
            Focus::Title => match key.code {
                KeyCode::Enter | KeyCode::Tab | KeyCode::Down => self.focus = Focus::Topics,
                _ => {
                    self.title.handle_key(key);
                }
            },
            Focus::Topics | Focus::Problems => match key.code {
                KeyCode::Enter if self.focus == Focus::Topics => return Step::Pick(Links::Topics),
                KeyCode::Enter => return Step::Pick(Links::Problems),
                KeyCode::Tab | KeyCode::Down => self.focus = self.focus.step(1),
                KeyCode::BackTab | KeyCode::Up => self.focus = self.focus.step(-1),
                _ => {}
            },
            Focus::Body => match key.code {
                // Tab stays in the body: it indents (Markdown lists, code).
                KeyCode::BackTab => self.focus = Focus::Problems,
                KeyCode::Up if self.body.cursor().0 == 0 => self.focus = Focus::Problems,
                _ => {
                    self.body.input(key);
                }
            },
        }
        Step::Stay
    }

    /// Edit the topics or problems in a picker over the editor.
    fn pick(
        &mut self,
        terminal: &mut DefaultTerminal,
        app: &App,
        message: &Message,
        links: Links,
    ) -> Result<()> {
        // The ticked ids are copied: the background below borrows the whole
        // editor. One arm per link type, as topic and problem ids differ.
        match links {
            Links::Topics => {
                let items = picker::topic_items(&app.categories, &app.topics);
                let checked = self.topic_ids.clone();
                let background = |f: &mut Frame| self.draw(f, app, message);
                if let Some(ids) = picker::multi(terminal, background, "Topics", &items, &checked)?
                {
                    self.topic_ids = ids;
                }
            }
            Links::Problems => {
                let items = problem_items(app);
                let checked = self.problem_ids.clone();
                let background = |f: &mut Frame| self.draw(f, app, message);
                if let Some(ids) =
                    picker::multi(terminal, background, "Problems", &items, &checked)?
                {
                    self.problem_ids = ids;
                }
            }
        }
        Ok(())
    }

    fn draw(&mut self, frame: &mut Frame, app: &App, message: &Message) {
        let area = frame.area();
        if area.width < MIN_COLS || area.height < MIN_ROWS {
            let msg = format!("Terminal too small (min {MIN_COLS}x{MIN_ROWS})");
            frame.render_widget(Line::styled(msg, fg(RED)), area);
            return;
        }
        let [top, middle, bar] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Fill(1),
            Constraint::Length(1),
        ])
        .areas(area);

        let new = self.id.is_none();
        let summary = if self.changed() { "unsaved" } else { "" };
        header::draw(frame, top, Screen::Notes, summary);

        let block = rounded_box(if new { "New note" } else { "Edit note" }, DIM)
            .padding(Padding::horizontal(1));
        let inner = block.inner(middle);
        frame.render_widget(block, middle);
        let [title_row, topics_row, problems_row, rule, body] = Layout::vertical([
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Length(1),
            Constraint::Fill(1),
        ])
        .areas(inner);

        let field = self.label(frame, title_row, Focus::Title, "Title");
        let style = Style::new().add_modifier(Modifier::BOLD);
        let focused = self.focus == Focus::Title;
        self.title.render(frame, field, style, focused);

        let field = self.label(frame, topics_row, Focus::Topics, "Topics");
        let topics = topic_names(app, &self.topic_ids);
        frame.render_widget(names_line(topics, usize::from(field.width)), field);

        let field = self.label(frame, problems_row, Focus::Problems, "Problems");
        let problems = problem_names(app, &self.problem_ids);
        frame.render_widget(names_line(problems, usize::from(field.width)), field);

        frame.render_widget(
            Line::styled("─".repeat(usize::from(rule.width)), fg(DIM)),
            rule,
        );
        // The cursor (reverse video) only shows in the focused field.
        let cursor = if self.focus == Focus::Body {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        self.body.set_cursor_style(cursor);

        self.wide = area.width >= SPLIT_COLS;
        if self.side_preview() {
            let [edit, gap, preview] = Layout::horizontal([
                Constraint::Fill(1),
                Constraint::Length(3),
                Constraint::Fill(1),
            ])
            .areas(body);
            frame.render_widget(&self.body, edit);
            // A vertical rule between them, joined to the one above.
            let x = gap.x + 1;
            let bar_col = Rect { x, width: 1, ..gap };
            let bars = vec![Line::styled("│", fg(DIM)); usize::from(gap.height)];
            frame.render_widget(Paragraph::new(bars), bar_col);
            let label = Rect {
                x,
                width: rule.right().saturating_sub(x),
                ..rule
            };
            frame.render_widget(Line::styled("┬─ preview ", fg(DIM)), label);
            self.draw_preview(frame, preview, true);
        } else if self.only_preview() {
            let label = Rect {
                x: rule.x + 1,
                width: rule.width.saturating_sub(1),
                ..rule
            };
            frame.render_widget(Line::styled(" preview ", fg(DIM)), label);
            self.draw_preview(frame, body, false);
        } else {
            frame.render_widget(&self.body, body);
        }

        let preview_key = if self.side_preview() {
            "hide preview"
        } else if self.only_preview() {
            "edit"
        } else {
            "preview"
        };
        let hints: Vec<(&str, &str)> = match self.focus {
            Focus::Title => vec![("enter", "next"), ("^s", "save"), ("esc", "close")],
            Focus::Topics | Focus::Problems => vec![
                ("enter", "choose"),
                ("tab", "next"),
                ("^s", "save"),
                ("esc", "close"),
            ],
            Focus::Body if self.only_preview() => vec![
                ("f2", preview_key),
                ("j/k", "scroll"),
                ("^e", "editor"),
                ("^s", "save"),
                ("esc", "close"),
            ],
            Focus::Body => vec![
                ("shift-tab", "back"),
                ("f2", preview_key),
                ("^e", "editor"),
                ("^s", "save"),
                ("esc", "close"),
            ],
        };
        keybar::draw(frame, bar, &hints, message);
    }

    /// The body rendered from Markdown. `follow`: scroll with the cursor (the
    /// preview next to the body); otherwise the user scrolls it.
    fn draw_preview(&mut self, frame: &mut Frame, area: Rect, follow: bool) {
        let rendered = markdown::render(&self.body_text(), usize::from(area.width));
        let rows = usize::from(area.height);
        let total_rows = rendered.lines.len();
        self.preview_max = total_rows.saturating_sub(rows);
        if follow {
            // The cursor's place in the text, the same place in the preview.
            let row = self.body.cursor().0;
            let total = self.body.lines().len().max(1);
            self.preview_scroll = (row * total_rows / total).saturating_sub(rows / 2);
        }
        self.preview_scroll = self.preview_scroll.min(self.preview_max);
        rendered.draw(frame, area, self.preview_scroll);
    }

    /// "› Label     " at the start of `area`: the mark and the label's colour
    /// show where the focus is. Returns the area left for the value.
    fn label(&self, frame: &mut Frame, area: Rect, field: Focus, label: &str) -> Rect {
        let focused = self.focus == field;
        let (mark, label_style) = if focused {
            ("› ", bold(ACCENT))
        } else {
            ("  ", fg(DIM))
        };
        let line = Line::from(vec![
            Span::styled(mark, bold(ACCENT)),
            Span::styled(format!("{label:<LABEL_COLS$}"), label_style),
        ]);
        let used = line.width() as u16;
        frame.render_widget(line, area);
        Rect {
            x: area.x + used,
            width: area.width.saturating_sub(used),
            ..area
        }
    }
}

/// The body's editing area holding `text`, cursor at the start.
fn body_area(text: &str) -> TextArea<'static> {
    // split('\n'), not lines(): keeps a final empty line.
    let mut body = TextArea::new(text.split('\n').map(String::from).collect());
    body.set_wrap_mode(WrapMode::WordOrGlyph);
    body.set_cursor_line_style(Style::new()); // no underline on the cursor's line
    body.set_placeholder_text("Write in Markdown…");
    body.set_placeholder_style(fg(DIM));
    body
}

/// Every problem, by name, for the problems picker (also those the active
/// filter hides).
fn problem_items(app: &App) -> Vec<PickerItem<Problem>> {
    let mut items: Vec<PickerItem<Problem>> = app
        .problem_names
        .iter()
        .map(|(&id, name)| PickerItem {
            label: name.clone(),
            id: Some(id),
            ..Default::default()
        })
        .collect();
    items.sort_by_cached_key(|i| (i.label.to_lowercase(), i.id));
    items
}

fn topic_names(app: &App, ids: &IdSet<Topic>) -> Vec<String> {
    ids.iter()
        .filter_map(|id| find(&app.topics, id))
        .map(|t| t.name.clone())
        .collect()
}

fn problem_names(app: &App, ids: &IdSet<Problem>) -> Vec<String> {
    ids.iter()
        .filter_map(|id| app.problem_names.get(&id).cloned())
        .collect()
}

/// "A, B, C" cut to `cols` columns, or a dimmed "—" for none.
fn names_line(names: Vec<String>, cols: usize) -> Line<'static> {
    if names.is_empty() {
        Line::styled("—", fg(DIM))
    } else {
        Line::raw(fit(&names.join(", "), cols).trim_end().to_string())
    }
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::db;

    fn app() -> App {
        App::new(db::open_in_memory().unwrap()).unwrap()
    }

    fn key(code: KeyCode) -> KeyEvent {
        KeyEvent::from(code)
    }

    fn ctrl(c: char) -> KeyEvent {
        KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL)
    }

    fn type_text(ed: &mut NoteEditor, app: &mut App, message: &mut Message, text: &str) {
        for c in text.chars() {
            let code = if c == '\n' {
                KeyCode::Enter
            } else {
                KeyCode::Char(c)
            };
            assert_eq!(ed.handle_key(app, message, key(code)), Step::Stay);
        }
    }

    fn render(ed: &mut NoteEditor, app: &App, message: &Message, cols: u16, rows: u16) -> String {
        let mut terminal = Terminal::new(TestBackend::new(cols, rows)).unwrap();
        terminal.draw(|f| ed.draw(f, app, message)).unwrap();
        let buf = terminal.backend().buffer();
        (0..rows)
            .map(|y| (0..cols).map(|x| buf[(x, y)].symbol()).collect::<String>())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn write_a_new_note_and_save() {
        let mut message = Message::default();
        let mut app = app();
        let mut ed = NoteEditor::new(None);
        assert_eq!(ed.focus, Focus::Title);

        type_text(&mut ed, &mut app, &mut message, "Segment tree");
        ed.handle_key(&mut app, &mut message, key(KeyCode::Enter)); // to Topics
        assert_eq!(ed.focus, Focus::Topics);
        ed.handle_key(&mut app, &mut message, key(KeyCode::Tab)); // Problems
        ed.handle_key(&mut app, &mut message, key(KeyCode::Tab)); // the body
        assert_eq!(ed.focus, Focus::Body);
        type_text(&mut ed, &mut app, &mut message, "# Lazy\npush down");

        assert_eq!(
            ed.handle_key(&mut app, &mut message, ctrl('s')),
            Step::Close { saved: true }
        );
        let n = app.selected_note().unwrap();
        assert_eq!(n.fields.title, "Segment tree");
        assert_eq!(n.fields.body, "# Lazy\npush down");
    }

    #[test]
    fn empty_title_is_not_saved() {
        let mut message = Message::default();
        let mut app = app();
        let mut ed = NoteEditor::new(None);
        type_text(&mut ed, &mut app, &mut message, "   "); // only spaces
        ed.focus = Focus::Body;
        type_text(&mut ed, &mut app, &mut message, "text");

        assert_eq!(ed.handle_key(&mut app, &mut message, ctrl('s')), Step::Stay);
        assert_eq!(
            message.text(),
            "Cannot save the note: the note title is empty"
        );
        assert_eq!(ed.focus, Focus::Title, "back to the field to fix");
        assert_eq!(ed.body_text(), "text", "the text is kept");
        assert!(app.notes.is_empty());
    }

    #[test]
    fn failed_save_keeps_the_editor_and_says_why() {
        let mut message = Message::default();
        let mut app = app();
        let n = NoteFields {
            title: "Gone".into(),
            ..NoteFields::default()
        };
        app.save_note(None, &n).unwrap().fresh();
        let mut gone = app.selected_note().unwrap().clone();
        gone.id = crate::db::testing::unknown(); // not stored

        let mut ed = NoteEditor::new(Some(gone));
        type_text(&mut ed, &mut app, &mut message, "text");
        assert_eq!(ed.handle_key(&mut app, &mut message, ctrl('s')), Step::Stay);
        assert_eq!(
            message.text(),
            "Cannot save the note: the note no longer exists"
        );
        assert_eq!(ed.body_text(), "text", "the text is kept");
    }

    #[test]
    fn closing_asks_only_with_changes() {
        let mut message = Message::default();
        let mut app = app();
        let mut ed = NoteEditor::new(None);
        let esc = key(KeyCode::Esc);
        assert_eq!(
            ed.handle_key(&mut app, &mut message, esc),
            Step::Close { saved: false }
        );

        type_text(&mut ed, &mut app, &mut message, "x");
        assert_eq!(ed.handle_key(&mut app, &mut message, esc), Step::AskUnsaved);
        assert_eq!(
            ed.handle_key(&mut app, &mut message, ctrl('c')),
            Step::AskUnsaved
        );

        // Typed and erased: nothing changed.
        ed.handle_key(&mut app, &mut message, key(KeyCode::Backspace));
        assert_eq!(
            ed.handle_key(&mut app, &mut message, esc),
            Step::Close { saved: false }
        );
    }

    #[test]
    fn edit_an_existing_note() {
        let mut message = Message::default();
        let mut app = app();
        let n = NoteFields {
            title: "Graphs".into(),
            body: "BFS\nDFS".into(),
            ..NoteFields::default()
        };
        app.save_note(None, &n).unwrap().fresh();
        let stored = app.selected_note().unwrap().clone();

        let mut ed = NoteEditor::new(Some(stored.clone()));
        assert_eq!(ed.focus, Focus::Body, "an existing note opens on its body");
        assert!(!ed.changed());

        ed.handle_key(&mut app, &mut message, key(KeyCode::End));
        type_text(&mut ed, &mut app, &mut message, "!");
        assert!(ed.changed());
        assert_eq!(
            ed.handle_key(&mut app, &mut message, ctrl('s')),
            Step::Close { saved: true }
        );

        let got = app.selected_note().unwrap();
        assert_eq!(got.id, stored.id);
        assert_eq!(
            got.fields.body, "BFS!\nDFS",
            "the cursor starts on the first line"
        );
        assert_eq!(app.notes.len(), 1);
    }

    #[test]
    fn moving_between_title_and_body() {
        let mut message = Message::default();
        let mut app = app();
        let mut ed = NoteEditor::new(Some(Note::fake("T", "a\nb")));
        // Tab in the body indents instead of leaving it.
        ed.handle_key(&mut app, &mut message, key(KeyCode::Tab));
        assert_eq!(ed.focus, Focus::Body);
        assert_eq!(ed.body_text(), "    a\nb");

        ed.handle_key(&mut app, &mut message, key(KeyCode::Down)); // second line
        ed.handle_key(&mut app, &mut message, key(KeyCode::Up)); // first line
        assert_eq!(ed.focus, Focus::Body);
        ed.handle_key(&mut app, &mut message, key(KeyCode::Up)); // above the first: Problems
        assert_eq!(ed.focus, Focus::Problems);
        ed.handle_key(&mut app, &mut message, key(KeyCode::Up));
        assert_eq!(ed.focus, Focus::Topics);
        ed.handle_key(&mut app, &mut message, key(KeyCode::BackTab));
        assert_eq!(ed.focus, Focus::Title);
        ed.handle_key(&mut app, &mut message, key(KeyCode::Up)); // already the first field
        assert_eq!(ed.focus, Focus::Title);
        ed.handle_key(&mut app, &mut message, key(KeyCode::Tab));
        ed.handle_key(&mut app, &mut message, key(KeyCode::Down));
        ed.handle_key(&mut app, &mut message, key(KeyCode::Tab));
        assert_eq!(ed.focus, Focus::Body);
        ed.handle_key(&mut app, &mut message, key(KeyCode::BackTab));
        assert_eq!(ed.focus, Focus::Problems);
    }

    #[test]
    fn keeps_the_body_exactly() {
        // A final newline and blank lines survive a round trip.
        let ed = NoteEditor::new(Some(Note::fake("T", "a\n\nb\n")));
        assert_eq!(ed.body_text(), "a\n\nb\n");
        assert!(!ed.changed());
    }

    #[test]
    fn draws_title_body_and_hints() {
        let mut message = Message::default();
        let mut app = app();
        let mut ed = NoteEditor::new(None);
        let screen = render(&mut ed, &app, &message, 60, 12);
        println!("{screen}");
        assert!(screen.contains("╭─ New note "));
        assert!(screen.contains("│ › Title "));
        assert!(screen.contains("│   Topics    —") && screen.contains("│   Problems  —"));
        assert!(screen.contains("Write in Markdown…"), "placeholder");
        assert!(screen.contains("enter next   ^s save   esc close"));

        type_text(&mut ed, &mut app, &mut message, "Graphs");
        ed.focus = Focus::Body;
        type_text(&mut ed, &mut app, &mut message, "BFS");
        let screen = render(&mut ed, &app, &message, 60, 12);
        println!("{screen}");
        assert!(
            screen.contains("│   Title     Graphs"),
            "no mark when not focused"
        );
        assert!(screen.contains("│ BFS"));
        assert!(screen.contains("unsaved"));
        assert!(screen.contains("shift-tab back"));
    }

    #[test]
    fn long_lines_wrap() {
        let message = Message::default();
        let app = app();
        let mut ed = NoteEditor::new(Some(Note::fake("T", &"word ".repeat(20))));
        let screen = render(&mut ed, &app, &message, 40, 12);
        println!("{screen}");
        let rows = screen.lines().filter(|l| l.contains("word")).count();
        assert!(rows >= 3, "100 columns of text in 36: several rows");
    }

    #[test]
    fn too_small_terminal() {
        let screen = render(
            &mut NoteEditor::new(None),
            &app(),
            &Message::default(),
            39,
            12,
        );
        assert!(screen.starts_with("Terminal too small (min 40x10)"));
    }

    /// A problem named `name` on the first platform, saved; returns its id.
    fn add_problem(app: &mut App, name: &str) -> Id<Problem> {
        let p = crate::model::ProblemFields::named(name, app.platforms[0].id);
        app.save_problem(None, &p).unwrap().fresh();
        app.selected().unwrap().id
    }

    #[test]
    fn links_are_saved_and_count_as_changes() {
        let mut message = Message::default();
        let mut app = app();
        let problem_id = add_problem(&mut app, "Two Sum");
        let topic_id = app.topics[0].id;

        let mut ed = NoteEditor::new(None);
        type_text(&mut ed, &mut app, &mut message, "Hashing");
        // What the pickers would return:
        ed.topic_ids = [topic_id].into_iter().collect();
        ed.problem_ids = [problem_id].into_iter().collect();
        assert_eq!(
            ed.handle_key(&mut app, &mut message, ctrl('s')),
            Step::Close { saved: true }
        );

        let n = app.selected_note().unwrap().clone();
        assert_eq!(n.fields.topic_ids.iter().collect::<Vec<_>>(), [topic_id]);
        assert_eq!(
            n.fields.problem_ids.iter().collect::<Vec<_>>(),
            [problem_id]
        );

        // Reopened: no changes until a link changes.
        let mut ed = NoteEditor::new(Some(n));
        assert!(!ed.changed());
        ed.problem_ids = IdSet::default();
        assert!(ed.changed());
        assert_eq!(
            ed.handle_key(&mut app, &mut message, key(KeyCode::Esc)),
            Step::AskUnsaved
        );
    }

    #[test]
    fn enter_on_a_link_field_opens_its_picker() {
        let mut message = Message::default();
        let mut app = app();
        let mut ed = NoteEditor::new(None);
        ed.handle_key(&mut app, &mut message, key(KeyCode::Tab));
        let enter = key(KeyCode::Enter);
        assert_eq!(
            ed.handle_key(&mut app, &mut message, enter),
            Step::Pick(Links::Topics)
        );
        ed.handle_key(&mut app, &mut message, key(KeyCode::Down));
        assert_eq!(
            ed.handle_key(&mut app, &mut message, enter),
            Step::Pick(Links::Problems)
        );
        // Other keys do nothing on a link field.
        assert_eq!(
            ed.handle_key(&mut app, &mut message, key(KeyCode::Char('x'))),
            Step::Stay
        );
        assert!(!ed.changed());
    }

    #[test]
    fn problem_items_are_every_problem_by_name() {
        let mut app = app();
        for name in ["beta", "Alpha", "gamma"] {
            add_problem(&mut app, name);
        }
        app.cycle_status().unwrap().fresh(); // unsolved only
        app.cycle_status().unwrap().fresh(); // solved only: none listed on the main screen
        assert!(app.problems.is_empty());
        let labels: Vec<String> = problem_items(&app).into_iter().map(|i| i.label).collect();
        assert_eq!(
            labels,
            ["Alpha", "beta", "gamma"],
            "all, sorted ignoring case"
        );
    }

    #[test]
    fn draws_linked_names() {
        let message = Message::default();
        let mut app = app();
        let problem_id = add_problem(&mut app, "Static Range Minimum Queries");
        let mut ed = NoteEditor::new(None);
        ed.topic_ids = [app.topics[0].id, app.topics[1].id].into_iter().collect();
        ed.problem_ids = [problem_id].into_iter().collect();
        ed.focus = Focus::Problems;

        let screen = render(&mut ed, &app, &message, 60, 12);
        println!("{screen}");
        let topics = format!(
            "│   Topics    {}, {}",
            app.topics[0].name, app.topics[1].name
        );
        assert!(screen.contains(&topics));
        assert!(screen.contains("│ › Problems  Static Range Minimum Queries"));
        assert!(screen.contains("enter choose   tab next"));
    }

    #[test]
    fn wide_shows_a_live_preview() {
        let mut message = Message::default();
        let mut app = app();
        let mut ed = NoteEditor::new(Some(Note::fake("T", "## Lazy\n- push down")));
        let screen = render(&mut ed, &app, &message, 130, 14);
        println!("{screen}");
        assert!(screen.contains("- push down"), "the text being edited");
        assert!(screen.contains("• push down"), "and rendered");
        assert!(screen.contains("┬─ preview"));
        assert!(screen.contains("f2 hide preview"));

        // It follows the edits.
        ed.handle_key(&mut app, &mut message, key(KeyCode::End));
        type_text(&mut ed, &mut app, &mut message, " now");
        assert!(render(&mut ed, &app, &message, 130, 14).contains("## Lazy now"));

        ed.handle_key(&mut app, &mut message, key(KeyCode::F(2)));
        let screen = render(&mut ed, &app, &message, 130, 14);
        assert!(!screen.contains("• push down") && screen.contains("f2 preview"));
    }

    #[test]
    fn ctrl_and_alt_keys_do_nothing_outside_text_fields() {
        let mut message = Message::default();
        let mut app = app();
        let mut ed = NoteEditor::new(None);
        let ctrl_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL);
        let alt_enter = KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT);
        for focus in [Focus::Topics, Focus::Problems] {
            ed.focus = focus;
            for k in [ctrl_enter, alt_enter] {
                assert_eq!(ed.handle_key(&mut app, &mut message, k), Step::Stay);
            }
            // Ctrl-E (and Ctrl-S) still work from every field.
            assert_eq!(
                ed.handle_key(&mut app, &mut message, ctrl('e')),
                Step::External
            );
        }

        // The preview alone (narrow, F2): Ctrl-j does not scroll it.
        ed.focus = Focus::Body;
        ed.preview_toggled = true;
        ed.preview_max = 10;
        assert!(ed.only_preview());
        let ctrl_j = KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL);
        ed.handle_key(&mut app, &mut message, ctrl_j);
        assert_eq!(ed.preview_scroll, 0);
        ed.handle_key(&mut app, &mut message, key(KeyCode::Char('j')));
        assert_eq!(ed.preview_scroll, 1);
        assert_eq!(
            ed.handle_key(&mut app, &mut message, ctrl('e')),
            Step::External
        );

        // The title still takes them, even with the preview alone.
        ed.focus = Focus::Title;
        type_text(&mut ed, &mut app, &mut message, "Segment tree");
        ed.handle_key(&mut app, &mut message, ctrl('u'));
        assert_eq!(ed.title.text(), "");
    }

    #[test]
    fn narrow_switches_between_body_and_preview() {
        let mut message = Message::default();
        let mut app = app();
        let mut ed = NoteEditor::new(Some(Note::fake("T", "- push down")));
        let screen = render(&mut ed, &app, &message, 60, 14);
        assert!(screen.contains("- push down") && !screen.contains("• push down"));

        ed.handle_key(&mut app, &mut message, key(KeyCode::F(2)));
        let screen = render(&mut ed, &app, &message, 60, 14);
        println!("{screen}");
        assert!(screen.contains("• push down") && !screen.contains("- push down"));
        assert!(screen.contains("f2 edit   j/k scroll"));

        // Keys scroll, they do not type into the hidden body.
        type_text(&mut ed, &mut app, &mut message, "jkx");
        assert_eq!(ed.body_text(), "- push down");
        ed.handle_key(&mut app, &mut message, key(KeyCode::F(2)));
        assert!(render(&mut ed, &app, &message, 60, 14).contains("- push down"));
    }

    #[test]
    fn side_preview_follows_the_cursor() {
        let message = Message::default();
        let app = app();
        let body: Vec<String> = (1..=60).map(|i| format!("line {i}")).collect();
        let mut ed = NoteEditor::new(Some(Note::fake("T", &body.join("\n"))));
        let screen = render(&mut ed, &app, &message, 130, 20);
        assert!(!screen.contains("line 60"));
        ed.body.move_cursor(ratatui_textarea::CursorMove::Bottom);
        let screen = render(&mut ed, &app, &message, 130, 20);
        println!("{screen}");
        // Both the editor and the preview show the end.
        assert_eq!(screen.matches("line 60").count(), 2);
    }

    #[test]
    fn ctrl_e_asks_for_the_users_editor() {
        let mut message = Message::default();
        let mut app = app();
        let mut ed = NoteEditor::new(None);
        // From any field; on the title it no longer means "end of line".
        assert_eq!(
            ed.handle_key(&mut app, &mut message, ctrl('e')),
            Step::External
        );
        ed.focus = Focus::Body;
        assert_eq!(
            ed.handle_key(&mut app, &mut message, ctrl('e')),
            Step::External
        );
    }

    #[test]
    fn the_edited_body_replaces_the_old_one() {
        let mut message = Message::default();
        let mut app = app();
        let mut ed = NoteEditor::new(Some(Note::fake("T", "one\ntwo\nthree")));
        ed.handle_key(&mut app, &mut message, key(KeyCode::Down));
        ed.handle_key(&mut app, &mut message, key(KeyCode::Down)); // on "three"

        ed.set_body("one\ntwo\nthree"); // saved without changes
        assert!(!ed.changed());

        ed.set_body("one\n2\nthree\nfour");
        assert!(ed.changed());
        assert_eq!(ed.body_text(), "one\n2\nthree\nfour");
        assert_eq!(ed.body.cursor().0, 2, "still on the third line");

        ed.set_body("short"); // fewer lines: on the last one
        assert_eq!(ed.body.cursor().0, 0);
    }
}
