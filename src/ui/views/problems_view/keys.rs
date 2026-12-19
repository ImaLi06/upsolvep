//! The problems screen's key tables: the problem list, the details shown
//! alone on a narrow screen, and the notes panel (see `ui::keymap`).

use ratatui::crossterm::event::KeyCode;

use crate::ui::keymap::{Binding, Section};

/// What a key does on the problem list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ListAction {
    Down,
    Up,
    PageDown,
    PageUp,
    First,
    Last,
    Add,
    Edit,
    Details,
    ToggleSolved,
    CycleStatus,
    Filter,
    Delete,
    ToggleTopics,
    Notes,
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
        Self::Add,
        Self::Edit,
        Self::Details,
        Self::ToggleSolved,
        Self::CycleStatus,
        Self::Filter,
        Self::Delete,
        Self::ToggleTopics,
        Self::Notes,
        Self::Quit,
        Self::Help,
    ];
}

/// The problem list's keys. Hints in key bar order, with short labels so
/// that all but `q quit` fit in 80 columns (j/k is obvious); `? help` goes
/// last, as the key bar keeps it, and lists the rest (`t`, `q`, ...).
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
        action: ListAction::Add,
        keys: &[KeyCode::Char('a')],
        shown: "a",
        label: "add a problem",
        section: Section::Problems,
        hint: Some(("a", "add")),
    },
    Binding {
        action: ListAction::Edit,
        keys: &[KeyCode::Char('e'), KeyCode::Enter],
        shown: "e Enter",
        label: "edit",
        section: Section::Problems,
        hint: Some(("e", "edit")),
    },
    // Side by side the details are always shown: the key does nothing
    // there, and its hint is left out (see `list_hints`).
    Binding {
        action: ListAction::Details,
        keys: &[KeyCode::Char('l'), KeyCode::Right],
        shown: "l →",
        label: "details (below 80 columns)",
        section: Section::Problems,
        hint: Some(("l", "details")),
    },
    Binding {
        action: ListAction::ToggleSolved,
        keys: &[KeyCode::Char(' ')],
        shown: "space",
        label: "solved / unsolved",
        section: Section::Problems,
        hint: Some(("space", "solved")),
    },
    Binding {
        action: ListAction::CycleStatus,
        keys: &[KeyCode::Char('s')],
        shown: "s",
        label: "show all / unsolved / solved",
        section: Section::Problems,
        // The label is the status shown now (see `list_hints`).
        hint: Some(("s", "status")),
    },
    Binding {
        action: ListAction::Filter,
        keys: &[KeyCode::Char('f')],
        shown: "f",
        label: "filter by topic, saved filters",
        section: Section::Problems,
        hint: Some(("f", "filter")),
    },
    Binding {
        action: ListAction::Delete,
        keys: &[KeyCode::Char('d')],
        shown: "d",
        label: "delete",
        section: Section::Problems,
        hint: Some(("d", "delete")),
    },
    Binding {
        action: ListAction::ToggleTopics,
        keys: &[KeyCode::Char('t')],
        shown: "t",
        label: "hide / show topics",
        section: Section::Problems,
        hint: None,
    },
    Binding {
        action: ListAction::Notes,
        keys: &[KeyCode::Char('n')],
        shown: "n",
        label: "the problem's notes",
        section: Section::Notes,
        hint: None,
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

/// What a key does while the details of a problem take the narrow screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DetailsAction {
    Next,
    Previous,
    Edit,
    ToggleSolved,
    Notes,
    Delete,
    ToggleTopics,
    Back,
    Help,
}

impl DetailsAction {
    /// Every action, for the table tests.
    #[cfg(test)]
    const ALL: &[Self] = &[
        Self::Next,
        Self::Previous,
        Self::Edit,
        Self::ToggleSolved,
        Self::Notes,
        Self::Delete,
        Self::ToggleTopics,
        Self::Back,
        Self::Help,
    ];
}

/// The keys of the details on a narrow screen, hints in key bar order:
/// the way back first, `? help` last (the key bar keeps it).
pub(super) const DETAILS_KEYS: &[Binding<DetailsAction>] = &[
    // q backs out too: it never quits from the details.
    Binding {
        action: DetailsAction::Back,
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
        action: DetailsAction::Next,
        keys: &[KeyCode::Char('j'), KeyCode::Down],
        shown: "j ↓",
        label: "next problem",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: DetailsAction::Previous,
        keys: &[KeyCode::Char('k'), KeyCode::Up],
        shown: "k ↑",
        label: "previous problem",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: DetailsAction::Edit,
        keys: &[KeyCode::Char('e'), KeyCode::Enter],
        shown: "e Enter",
        label: "edit",
        section: Section::Problems,
        hint: Some(("e", "edit")),
    },
    Binding {
        action: DetailsAction::ToggleSolved,
        keys: &[KeyCode::Char(' ')],
        shown: "space",
        label: "solved / unsolved",
        section: Section::Problems,
        hint: Some(("space", "solved")),
    },
    Binding {
        action: DetailsAction::Notes,
        keys: &[KeyCode::Char('n')],
        shown: "n",
        label: "the problem's notes",
        section: Section::Notes,
        hint: Some(("n", "notes")),
    },
    Binding {
        action: DetailsAction::Delete,
        keys: &[KeyCode::Char('d')],
        shown: "d",
        label: "delete",
        section: Section::Problems,
        hint: Some(("d", "delete")),
    },
    Binding {
        action: DetailsAction::ToggleTopics,
        keys: &[KeyCode::Char('t')],
        shown: "t",
        label: "hide / show topics",
        section: Section::Problems,
        hint: None,
    },
    Binding {
        action: DetailsAction::Help,
        keys: &[KeyCode::Char('?')],
        shown: "?",
        label: "this help",
        section: Section::General,
        hint: Some(("?", "help")),
    },
];

/// What a key does while the notes panel has the focus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PanelAction {
    Read,
    Down,
    Up,
    First,
    Last,
    Back,
    Help,
}

impl PanelAction {
    /// Every action, for the table tests.
    #[cfg(test)]
    const ALL: &[Self] = &[
        Self::Read,
        Self::Down,
        Self::Up,
        Self::First,
        Self::Last,
        Self::Back,
        Self::Help,
    ];
}

/// The notes panel's keys, hints in key bar order.
pub(super) const PANEL_KEYS: &[Binding<PanelAction>] = &[
    Binding {
        action: PanelAction::Read,
        keys: &[KeyCode::Enter, KeyCode::Char('l'), KeyCode::Right],
        shown: "Enter l →",
        label: "read the note",
        section: Section::Notes,
        hint: Some(("enter", "read")),
    },
    Binding {
        action: PanelAction::Down,
        keys: &[KeyCode::Char('j'), KeyCode::Down],
        shown: "j ↓",
        label: "down",
        section: Section::Move,
        hint: Some(("j/k", "move")),
    },
    Binding {
        action: PanelAction::Up,
        keys: &[KeyCode::Char('k'), KeyCode::Up],
        shown: "k ↑",
        label: "up",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: PanelAction::First,
        keys: &[KeyCode::Char('g'), KeyCode::Home],
        shown: "g Home",
        label: "first",
        section: Section::Move,
        hint: None,
    },
    Binding {
        action: PanelAction::Last,
        keys: &[KeyCode::Char('G'), KeyCode::End],
        shown: "G End",
        label: "last",
        section: Section::Move,
        hint: None,
    },
    // q backs out too: it never quits from inside a panel.
    Binding {
        action: PanelAction::Back,
        keys: &[
            KeyCode::Esc,
            KeyCode::Char('n'),
            KeyCode::Char('q'),
            KeyCode::Char('h'),
            KeyCode::Left,
        ],
        shown: "Esc n q h ←",
        label: "back to the list or the details",
        section: Section::General,
        hint: Some(("esc", "back")),
    },
    Binding {
        action: PanelAction::Help,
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
    fn every_details_action_has_one_row_and_no_key_is_twice() {
        assert_complete(DETAILS_KEYS, DetailsAction::ALL);
    }

    #[test]
    fn every_panel_action_has_one_row_and_no_key_is_twice() {
        assert_complete(PANEL_KEYS, PanelAction::ALL);
    }
}
