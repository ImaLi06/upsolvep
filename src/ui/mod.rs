//! Terminal user interface: draws the `app` state and turns keys into calls
//! to app actions.
//!
//! Never talks to the database directly. Depends on `app` and `model`.

mod external;
mod keymap;
mod message;
mod render;
mod theme;
mod time;
mod views;
mod widgets;

use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use ratatui::{DefaultTerminal, Frame};

use crate::app::App;
use crate::error::Result;
use message::Message;
use render::formula;
use views::notes_view::{self, NotesView};
use views::problems_view::{self, ProblemsView};

/// Smallest terminal the main screen fits in; below 80 columns it shows
/// one pane at a time.
const MAIN_MIN_COLS: u16 = 40;
/// Fewest rows the main screen fits in; see `MAIN_MIN_COLS`.
const MAIN_MIN_ROWS: u16 = 8;
/// Smallest terminal the problem form and the filter popup fit in, a
/// 60-column tmux split included. Below it they say the terminal is too
/// small, even where the screen under them still fits. Their layouts
/// assume at least this size.
const POPUP_MIN: (u16, u16) = (60, 14);

/// Take over the terminal, run until the user quits, and give the terminal
/// back as it was, even on error or panic.
pub fn run(app: &mut App) -> Result<()> {
    // Raw mode (keys one by one, no echo, Ctrl-S reaches us), alternate
    // screen, hidden cursor, and a panic hook that restores the terminal.
    let mut terminal = ratatui::try_init()?;
    // Can it show images (formulas)? Asked now: after entering the
    // alternate screen, before reading keys.
    formula::init();
    let result = main_loop(&mut terminal, app);
    ratatui::restore();
    result
}

fn main_loop(terminal: &mut DefaultTerminal, app: &mut App) -> Result<()> {
    let mut ui = Ui::default();
    loop {
        // Every frame redraws everything from the state; ratatui sends the
        // terminal only what changed.
        terminal.draw(|frame| ui.draw(frame, app))?;
        let Some(key) = read_key()? else {
            continue; // resize or other event: just redraw
        };
        ui.message.clear(); // a message lasts until the next key
        match ui.handle_key(app, key) {
            Outcome::Stay => {}
            Outcome::Open(modal) => ui.open(terminal, app, modal)?,
            Outcome::Quit => return Ok(()),
        }
    }
}

/// The top-level screens, one tab each in the header.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Screen {
    #[default]
    Problems,
    Notes,
}

impl Screen {
    /// In tab order.
    const ALL: [Screen; 2] = [Screen::Problems, Screen::Notes];

    /// The key that jumps to it.
    fn key(self) -> char {
        match self {
            Screen::Problems => '1',
            Screen::Notes => '2',
        }
    }

    fn title(self) -> &'static str {
        match self {
            Screen::Problems => "Problems",
            Screen::Notes => "Notes",
        }
    }

    /// The next one in tab order, after the last the first.
    fn next(self) -> Screen {
        let i = Screen::ALL.iter().position(|&s| s == self).unwrap_or(0);
        Screen::ALL[(i + 1) % Screen::ALL.len()]
    }
}

/// What a key on a screen asks for: nothing more, a modal `M` to open (the
/// loop that owns the terminal opens it), or to quit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome<M> {
    Stay,
    Open(M),
    Quit,
}

impl<M> Outcome<M> {
    /// The same outcome, with the modal turned into another type.
    fn map<N>(self, f: impl FnOnce(M) -> N) -> Outcome<N> {
        match self {
            Outcome::Stay => Outcome::Stay,
            Outcome::Open(modal) => Outcome::Open(f(modal)),
            Outcome::Quit => Outcome::Quit,
        }
    }
}

/// A modal of one of the screens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Modal {
    Problems(problems_view::Modal),
    Notes(notes_view::Modal),
}

/// The active screen and the state of every screen (kept while hidden, so
/// coming back finds it as it was).
#[derive(Default)]
struct Ui {
    screen: Screen,
    problems: ProblemsView,
    notes: NotesView,
    message: Message,
}

impl Ui {
    fn draw(&mut self, frame: &mut Frame, app: &App) {
        match self.screen {
            Screen::Problems => self.problems.draw(frame, app, &self.message),
            Screen::Notes => self.notes.draw(frame, app, &self.message),
        }
    }

    /// Keys every screen shares (Ctrl-C, switching screens), then the
    /// active screen's keys.
    fn handle_key(&mut self, app: &mut App, key: KeyEvent) -> Outcome<Modal> {
        if is_ctrl_c(key) {
            return Outcome::Quit;
        }
        if !key
            .modifiers
            .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT)
        {
            let jump = Screen::ALL
                .into_iter()
                .find(|s| key.code == KeyCode::Char(s.key()));
            if let Some(s) = jump {
                self.screen = s;
                return Outcome::Stay;
            }
            if matches!(key.code, KeyCode::Tab | KeyCode::BackTab) {
                // Two screens: forwards and backwards are the same.
                self.screen = self.screen.next();
                return Outcome::Stay;
            }
        }
        match self.screen {
            Screen::Problems => self
                .problems
                .handle_key(app, &mut self.message, key)
                .map(Modal::Problems),
            Screen::Notes => self.notes.handle_key(app, key).map(Modal::Notes),
        }
    }

    fn open(&mut self, terminal: &mut DefaultTerminal, app: &mut App, modal: Modal) -> Result<()> {
        match modal {
            Modal::Problems(m) => self.problems.open(terminal, app, &mut self.message, m),
            Modal::Notes(m) => self.notes.open(terminal, app, &mut self.message, m),
        }
    }
}

/// Block until the next event. Returns the key for a key press, `None` for
/// anything else (resize, key release, mouse, ...).
fn read_key() -> Result<Option<KeyEvent>> {
    match event::read()? {
        Event::Key(key) if key.kind == KeyEventKind::Press => Ok(Some(key)),
        _ => Ok(None),
    }
}

/// Ctrl-C: quits on the main screen, cancels a popup (like Esc).
fn is_ctrl_c(key: KeyEvent) -> bool {
    key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL)
}

/// Esc or Ctrl-C: close a popup without doing anything.
fn is_cancel(key: KeyEvent) -> bool {
    key.code == KeyCode::Esc || is_ctrl_c(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;

    fn app() -> App {
        App::new(db::open_in_memory().unwrap()).unwrap()
    }

    #[test]
    fn number_keys_and_tab_switch_screens() {
        let (mut app, mut ui) = (app(), Ui::default());
        assert_eq!(ui.screen, Screen::Problems);

        let press = |ui: &mut Ui, app: &mut App, code| ui.handle_key(app, KeyEvent::from(code));
        press(&mut ui, &mut app, KeyCode::Char('2'));
        assert_eq!(ui.screen, Screen::Notes);
        press(&mut ui, &mut app, KeyCode::Char('2')); // already there
        assert_eq!(ui.screen, Screen::Notes);
        press(&mut ui, &mut app, KeyCode::Char('1'));
        assert_eq!(ui.screen, Screen::Problems);
        press(&mut ui, &mut app, KeyCode::Tab);
        assert_eq!(ui.screen, Screen::Notes);
        press(&mut ui, &mut app, KeyCode::BackTab);
        assert_eq!(ui.screen, Screen::Problems);

        // Alt-2 is not 2.
        ui.handle_key(
            &mut app,
            KeyEvent::new(KeyCode::Char('2'), KeyModifiers::ALT),
        );
        assert_eq!(ui.screen, Screen::Problems);
    }

    #[test]
    fn keys_go_to_the_active_screen() {
        let (mut app, mut ui) = (app(), Ui::default());
        let a = KeyEvent::from(KeyCode::Char('a'));
        assert_eq!(
            ui.handle_key(&mut app, a),
            Outcome::Open(Modal::Problems(problems_view::Modal::AddProblem))
        );
        ui.screen = Screen::Notes;
        assert_eq!(
            ui.handle_key(&mut app, a),
            Outcome::Open(Modal::Notes(notes_view::Modal::NewNote))
        );
    }

    #[test]
    fn q_quits_from_any_screen_but_esc_does_not() {
        for screen in Screen::ALL {
            let (mut app, mut ui) = (app(), Ui::default());
            ui.screen = screen;
            let q = KeyEvent::from(KeyCode::Char('q'));
            assert_eq!(ui.handle_key(&mut app, q), Outcome::Quit, "{screen:?}");
            let esc = KeyEvent::from(KeyCode::Esc);
            assert_eq!(ui.handle_key(&mut app, esc), Outcome::Stay, "{screen:?}");
        }
    }

    #[test]
    fn ctrl_c_quits_from_any_screen() {
        for screen in Screen::ALL {
            let (mut app, mut ui) = (app(), Ui::default());
            ui.screen = screen;
            let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
            assert_eq!(ui.handle_key(&mut app, ctrl_c), Outcome::Quit);
        }
    }

    #[test]
    fn question_mark_with_shift_opens_the_help_on_every_screen() {
        let (mut app, mut ui) = (app(), Ui::default());
        // Terminals send ? with Shift: only Ctrl and Alt are rejected.
        let question = KeyEvent::new(KeyCode::Char('?'), KeyModifiers::SHIFT);
        assert_eq!(
            ui.handle_key(&mut app, question),
            Outcome::Open(Modal::Problems(problems_view::Modal::Help))
        );
        ui.screen = Screen::Notes;
        assert_eq!(
            ui.handle_key(&mut app, question),
            Outcome::Open(Modal::Notes(notes_view::Modal::Help))
        );
    }

    #[test]
    fn esc_and_ctrl_c_cancel() {
        assert!(is_cancel(KeyEvent::from(KeyCode::Esc)));
        assert!(is_cancel(KeyEvent::new(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL
        )));
        assert!(!is_cancel(KeyEvent::from(KeyCode::Char('c'))));
    }
}
