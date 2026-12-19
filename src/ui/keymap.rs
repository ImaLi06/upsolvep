//! Key tables: each part of a screen lists its keys once, with what they
//! do. `handle_key` looks the key up in its table, the key bar shows the
//! rows that have a hint, and the help lists them all, so a key added to a
//! table shows up everywhere.

use ratatui::crossterm::event::KeyCode;

/// The group a key is listed under in the help.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Move,
    Problems,
    Notes,
    General,
    /// The keys every screen shares (switching screens, Ctrl-C).
    Screens,
}

impl Section {
    /// In the order the help lists them.
    pub const ALL: [Section; 5] = [
        Section::Move,
        Section::Problems,
        Section::Notes,
        Section::General,
        Section::Screens,
    ];

    /// Its heading in the help.
    pub fn title(self) -> &'static str {
        match self {
            Section::Move => "Move",
            Section::Problems => "Problems",
            Section::Notes => "Notes",
            Section::General => "General",
            Section::Screens => "Screens",
        }
    }
}

/// A hint in the key bar: the key and a short label ("e", "edit").
pub type Hint = (&'static str, &'static str);

/// One row of a key table: an action and the keys that trigger it.
pub struct Binding<A: 'static> {
    /// What the keys do.
    pub action: A,
    /// The keys that trigger it.
    pub keys: &'static [KeyCode],
    /// The keys as the help shows them ("e Enter").
    pub shown: &'static str,
    /// What the action does, as the help says it ("hide / show topics").
    pub label: &'static str,
    /// The help group it is listed under.
    pub section: Section,
    /// Shown in the key bar too, with this shorter text.
    pub hint: Option<Hint>,
}

/// The action `code` triggers in `table`, if any.
pub fn action<A: Copy>(table: &[Binding<A>], code: KeyCode) -> Option<A> {
    table
        .iter()
        .find(|b| b.keys.contains(&code))
        .map(|b| b.action)
}

/// The key bar hints of `table`, in its order, each with its action so the
/// view can change or drop hints that depend on the state.
pub fn hints<A: Copy>(table: &[Binding<A>]) -> impl Iterator<Item = (A, Hint)> + '_ {
    table
        .iter()
        .filter_map(|b| b.hint.map(|hint| (b.action, hint)))
}

/// One row of the help: keys, what they do and the group it goes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HelpRow {
    /// The keys, as `Binding::shown`.
    pub shown: &'static str,
    /// What they do, as `Binding::label`.
    pub label: &'static str,
    /// The group it is listed under.
    pub section: Section,
}

/// Every row of `table` as the help lists it, in table order.
pub fn help_rows<A>(table: &[Binding<A>]) -> impl Iterator<Item = HelpRow> + '_ {
    table.iter().map(|b| HelpRow {
        shown: b.shown,
        label: b.label,
        section: b.section,
    })
}

/// Check a table against every action it must handle: each action has
/// exactly one row, and no key is in two rows.
#[cfg(test)]
pub fn assert_complete<A: Copy + PartialEq + std::fmt::Debug>(table: &[Binding<A>], all: &[A]) {
    for &a in all {
        let rows = table.iter().filter(|b| b.action == a).count();
        assert_eq!(rows, 1, "{a:?} has {rows} rows");
    }
    assert_eq!(
        table.len(),
        all.len(),
        "a row for an action not in the list"
    );
    let keys: Vec<KeyCode> = table.iter().flat_map(|b| b.keys.iter().copied()).collect();
    for (i, k) in keys.iter().enumerate() {
        assert!(!keys[..i].contains(k), "{k:?} is in two rows");
    }
    assert!(
        table.iter().all(|b| !b.keys.is_empty()),
        "a row without keys"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Act {
        Down,
        Quit,
    }

    const TABLE: &[Binding<Act>] = &[
        Binding {
            action: Act::Down,
            keys: &[KeyCode::Char('j'), KeyCode::Down],
            shown: "j ↓",
            label: "down",
            section: Section::Move,
            hint: None,
        },
        Binding {
            action: Act::Quit,
            keys: &[KeyCode::Char('q')],
            shown: "q",
            label: "quit",
            section: Section::General,
            hint: Some(("q", "quit")),
        },
    ];

    #[test]
    fn every_key_of_a_row_triggers_its_action() {
        assert_eq!(action(TABLE, KeyCode::Char('j')), Some(Act::Down));
        assert_eq!(action(TABLE, KeyCode::Down), Some(Act::Down));
        assert_eq!(action(TABLE, KeyCode::Char('q')), Some(Act::Quit));
        assert_eq!(action(TABLE, KeyCode::Char('x')), None);
    }

    #[test]
    fn hints_are_the_rows_that_have_one() {
        let hints: Vec<_> = hints(TABLE).collect();
        assert_eq!(hints, [(Act::Quit, ("q", "quit"))]);
    }

    #[test]
    fn a_complete_table_passes() {
        assert_complete(TABLE, &[Act::Down, Act::Quit]);
    }

    #[test]
    #[should_panic(expected = "Quit has 0 rows")]
    fn a_missing_action_is_found() {
        assert_complete(&TABLE[..1], &[Act::Down, Act::Quit]);
    }

    #[test]
    #[should_panic(expected = "is in two rows")]
    fn a_key_in_two_rows_is_found() {
        let twice = [
            Binding {
                keys: &[KeyCode::Char('j')],
                ..TABLE[1]
            },
            Binding { ..TABLE[0] },
        ];
        assert_complete(&twice, &[Act::Quit, Act::Down]);
    }
}
