//! The notes screen's key tables: the note list and reading a note (see
//! `ui::keymap`).

use ratatui::crossterm::event::KeyCode;

use crate::ui::keymap::{Binding, Section};

/// What a key does on the note list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ListAction {
    Down,
    Up,
    PageDown,
    PageUp,
    First,
    Last,
    Open,
    New,
    Edit,
    Delete,
    Quit,
    Help,
}

impl ListAction {
    /// Every action, for the table tests.
    #[cfg(test)]
    const ALL: &[Self] = &[
        Self::Down,
        Self::Up,
        Self::PageDown,
        Self::PageUp,
        Self::First,
        Self::Last,
        Self::Open,
        Self::New,
        Self::Edit,
        Self::Delete,
        Self::Quit,
        Self::Help,
    ];
}

/// The note list's keys, hints in key bar order.
pub(super) const LIST_KEYS: &[Binding<ListAction>] = &[
    Binding {
        action: ListAction::Down,
        keys: &[KeyCode::Char('j'), KeyCode::Down],
        shown: "j ↓",
        label: "down",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: ListAction::Up,
        keys: &[KeyCode::Char('k'), KeyCode::Up],
        shown: "k ↑",
        label: "up",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: ListAction::PageDown,
        keys: &[KeyCode::PageDown],
        shown: "PgDn",
        label: "page down",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: ListAction::PageUp,
        keys: &[KeyCode::PageUp],
        shown: "PgUp",
        label: "page up",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: ListAction::First,
        keys: &[KeyCode::Char('g'), KeyCode::Home],
        shown: "g Home",
        label: "first",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: ListAction::Last,
        keys: &[KeyCode::Char('G'), KeyCode::End],
        shown: "G End",
        label: "last",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: ListAction::Open,
        keys: &[KeyCode::Enter, KeyCode::Char('l'), KeyCode::Right],
        shown: "Enter l →",
        label: "read the note",
        section: Section::Notes,
        hint: Some(("enter", "open")),
    },
    Binding {
        action: ListAction::New,
        keys: &[KeyCode::Char('a')],
        shown: "a",
        label: "write a new note",
        section: Section::Notes,
        hint: Some(("a", "new")),
    },
    Binding {
        action: ListAction::Edit,
        keys: &[KeyCode::Char('e')],
        shown: "e",
        label: "edit",
        section: Section::Notes,
        hint: Some(("e", "edit")),
    },
    Binding {
        action: ListAction::Delete,
        keys: &[KeyCode::Char('d')],
        shown: "d",
        label: "delete",
        section: Section::Notes,
        hint: Some(("d", "delete")),
    },
    Binding {
        action: ListAction::Quit,
        keys: &[KeyCode::Char('q')],
        shown: "q",
        label: "quit",
        section: Section::General,
        hint: Some(("q", "quit")),
    },
    Binding {
        action: ListAction::Help,
        keys: &[KeyCode::Char('?')],
        shown: "?",
        label: "this help",
        section: Section::General,
        hint: Some(("?", "help")),
    },
];

/// What a key does while reading a note.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReadAction {
    Down,
    Up,
    PageDown,
    PageUp,
    Top,
    Bottom,
    New,
    Edit,
    Delete,
    Back,
    Help,
}

impl ReadAction {
    /// Every action, for the table tests.
    #[cfg(test)]
    const ALL: &[Self] = &[
        Self::Down,
        Self::Up,
        Self::PageDown,
        Self::PageUp,
        Self::Top,
        Self::Bottom,
        Self::New,
        Self::Edit,
        Self::Delete,
        Self::Back,
        Self::Help,
    ];
}

/// The keys while reading a note, hints in key bar order: the way back
/// right after scrolling, so a narrow bar drops edit and delete first (the
/// last hint, `? help`, always stays).
pub(super) const READ_KEYS: &[Binding<ReadAction>] = &[
    Binding {
        action: ReadAction::Down,
        keys: &[KeyCode::Char('j'), KeyCode::Down],
        shown: "j ↓",
        label: "scroll down",
        section: Section::Move,
        hint: Some(("j/k", "scroll")),
    },
    Binding {
        action: ReadAction::Up,
        keys: &[KeyCode::Char('k'), KeyCode::Up],
        shown: "k ↑",
        label: "scroll up",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: ReadAction::PageDown,
        keys: &[KeyCode::PageDown, KeyCode::Char(' ')],
        shown: "PgDn space",
        label: "page down",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: ReadAction::PageUp,
        keys: &[KeyCode::PageUp],
        shown: "PgUp",
        label: "page up",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: ReadAction::Top,
        keys: &[KeyCode::Char('g'), KeyCode::Home],
        shown: "g Home",
        label: "top",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: ReadAction::Bottom,
        keys: &[KeyCode::Char('G'), KeyCode::End],
        shown: "G End",
        label: "bottom",
        section: Section::Move,
        hint: None,
    },
    // q backs out too: it never quits while reading.
    Binding {
        action: ReadAction::Back,
        keys: &[
            KeyCode::Esc,
            KeyCode::Char('q'),
            KeyCode::Char('h'),
            KeyCode::Left,
        ],
        shown: "Esc q h ←",
        label: "back to the list",
        section: Section::General,
        hint: Some(("esc", "back")),
    },
    Binding {
        action: ReadAction::New,
        keys: &[KeyCode::Char('a')],
        shown: "a",
        label: "write a new note",
        section: Section::Notes,
        hint: None,
    },
    Binding {
        action: ReadAction::Edit,
        keys: &[KeyCode::Char('e')],
        shown: "e",
        label: "edit",
        section: Section::Notes,
        hint: Some(("e", "edit")),
    },
    Binding {
        action: ReadAction::Delete,
        keys: &[KeyCode::Char('d')],
        shown: "d",
        label: "delete",
        section: Section::Notes,
        hint: Some(("d", "delete")),
    },
    Binding {
        action: ReadAction::Help,
        keys: &[KeyCode::Char('?')],
        shown: "?",
        label: "this help",
        section: Section::General,
        hint: Some(("?", "help")),
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::keymap::assert_complete;

    #[test]
    fn every_list_action_has_one_row_and_no_key_is_twice() {
        assert_complete(LIST_KEYS, ListAction::ALL);
    }

    #[test]
    fn every_read_action_has_one_row_and_no_key_is_twice() {
        assert_complete(READ_KEYS, ReadAction::ALL);
    }
}
