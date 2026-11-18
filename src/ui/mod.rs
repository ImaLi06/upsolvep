//! Terminal user interface: draws the `app` state and turns keys into calls
//! to app actions.
//!
//! Never talks to the database directly. Depends on `app` and `model`.

mod filter_view;
mod keybar;
mod picker;
mod popup;
mod problem_form;
mod problems_view;
mod text;
mod text_input;
mod theme;

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};

use crate::app::App;
use crate::error::Result;
use problems_view::ProblemsView;

/// Take over the terminal, run until the user quits, and give the terminal
/// back as it was, even on error or panic.
pub fn run(app: &mut App) -> Result<()> {
    // Raw mode (keys one by one, no echo, Ctrl-S reaches us), alternate
    // screen, hidden cursor, and a panic hook that restores the terminal.
    let mut terminal = ratatui::try_init()?;
    let result = main_loop(&mut terminal, app);
    ratatui::restore();
    result
}

fn main_loop(terminal: &mut DefaultTerminal, app: &mut App) -> Result<()> {
    let mut view = ProblemsView::default();
    while !app.quit {
        // Every frame redraws everything from the state; ratatui sends the
        // terminal only what changed.
        terminal.draw(|frame| view.draw(frame, app))?;
        let Some(key) = read_key()? else {
            continue; // resize or other event: just redraw
        };
        app.message.clear(); // a message lasts until the next key
        if let Some(modal) = view.handle_key(app, key) {
            view.open(terminal, app, modal)?;
        }
    }
    Ok(())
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
