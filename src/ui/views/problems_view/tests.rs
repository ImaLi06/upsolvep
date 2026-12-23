//! Tests of `problems_view`.

use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent};

use super::*;
use crate::app::testing::{delete_stored_filter, delete_stored_problem};
use crate::db;
use crate::model::{NoteFields, ProblemFields};
use crate::ui::message::Kind;

/// An app with three problems, listed as "Graph walk", "Two Sum"
/// (solved, two topics) and "Zeta"; the cursor on the first.
fn app() -> App {
    let mut app = App::new(db::open_in_memory().unwrap()).unwrap();
    let platform = app.platforms()[0].id;
    let topics = [app.topics()[0].id, app.topics()[1].id];
    for (name, solved, topic_ids) in [
        ("Two Sum", true, topics.to_vec()),
        ("Graph walk", false, vec![]),
        ("Zeta", false, vec![topics[1]]),
    ] {
        let p = ProblemFields {
            url: format!("https://example.com/{name}"),
            solved,
            topic_ids: topic_ids.into_iter().collect(),
            ..ProblemFields::named(name, platform)
        };
        app.save_problem(None, &p).unwrap().fresh();
    }
    app.move_cursor(-2); // from Zeta, saved last
    app
}

/// Draw one frame on a fake 100x16 terminal and return its text.
fn render(view: &mut ProblemsView, app: &App, message: &Message, cols: u16, rows: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(cols, rows)).unwrap();
    terminal
        .draw(|frame| view.draw(frame, app, message))
        .unwrap();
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

/// What the main loop does with a key: clear the message, then apply it.
fn press(view: &mut ProblemsView, app: &mut App, message: &mut Message, code: KeyCode) {
    message.clear();
    view.handle_key(app, message, KeyEvent::from(code));
}

#[test]
fn draws_list_details_and_keybar() {
    let message = Message::default();
    let mut app = app();
    app.move_cursor(1); // sorted by name: Graph walk, Two Sum, Zeta
    let screen = render(&mut ProblemsView::default(), &app, &message, 100, 16);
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
fn long_name_is_cut_before_the_platform_column() {
    let message = Message::default();
    let mut app = app();
    let platform = app.platforms()[0].clone();
    let p = ProblemFields {
        url: "https://example.com/long".into(),
        ..ProblemFields::named(&"x".repeat(200), platform.id)
    };
    app.save_problem(None, &p).unwrap().fresh();

    let screen = render(&mut ProblemsView::default(), &app, &message, 100, 16);
    // The list row (the details show the name too): unsolved mark, then the name.
    let row: Vec<char> = screen
        .lines()
        .find(|l| l.contains("○ xx"))
        .unwrap()
        .chars()
        .collect();
    // The list box, measured from its borders on screen.
    let left = row.iter().position(|&c| c == '│').unwrap();
    let right = left + 1 + row[left + 1..].iter().position(|&c| c == '│').unwrap();
    let inner = right - left - 1;
    // Cursor (1), mark (2) and three gaps (3) leave the rest to the name.
    let topic_cols = (inner / 3).min(TOPIC_MAX_COLS);
    let name_cols = inner - (1 + 2 + PLATFORM_COLS + topic_cols + 3);
    let name_x = left + 1 + 1 + 2 + 1;
    let name: String = row[name_x..name_x + name_cols].iter().collect();
    assert_eq!(name, format!("{}…", "x".repeat(name_cols - 1)));
    let platform_x = name_x + name_cols + 1;
    let platform_cell: String = row[platform_x..platform_x + PLATFORM_COLS].iter().collect();
    assert_eq!(platform_cell, fit(&platform.name, PLATFORM_COLS));
}

#[test]
fn t_hides_and_shows_the_topics() {
    let mut message = Message::default();
    let mut app = app();
    app.move_cursor(1); // Two Sum: two topics
    let topic = app.topics()[0].name.clone();
    let mut view = ProblemsView::default();
    let screen = render(&mut view, &app, &message, 100, 16);
    assert!(screen.contains(&topic));
    assert!(screen.contains("+1"));

    press(&mut view, &mut app, &mut message, KeyCode::Char('t'));
    let screen = render(&mut view, &app, &message, 100, 16);
    println!("{screen}");
    assert!(!screen.contains(&topic), "not in the list nor the details");
    assert!(!screen.contains(&app.topics()[1].name));
    assert!(!screen.contains("+1"));
    assert!(screen.contains("Topics"), "the heading stays");
    assert!(screen.contains("  hidden"));

    press(&mut view, &mut app, &mut message, KeyCode::Char('t'));
    let screen = render(&mut view, &app, &message, 100, 16);
    assert!(screen.contains(&topic));
    assert!(!screen.contains("hidden"));
}

#[test]
fn hiding_topics_keeps_the_columns_in_place() {
    let mut message = Message::default();
    let mut app = app();
    let platform = app.platforms()[0].name.clone();
    let mut view = ProblemsView::default();
    let shown = render(&mut view, &app, &message, 100, 16);

    press(&mut view, &mut app, &mut message, KeyCode::Char('t'));
    let hidden = render(&mut view, &app, &message, 100, 16);
    // Every list row is the same up to the end of the platform column.
    for name in ["Graph walk", "Two Sum", "Zeta"] {
        let platform_end = |screen: &str| {
            let row = screen.lines().find(|l| l.contains(name)).unwrap();
            let end = row.find(&platform).unwrap() + platform.len();
            row[..end].to_string()
        };
        assert_eq!(platform_end(&shown), platform_end(&hidden), "{name}");
    }
}

#[test]
fn t_is_ignored_in_the_notes_panel() {
    let mut message = Message::default();
    let mut app = app_with_notes();
    let mut view = ProblemsView::default();
    render(&mut view, &app, &message, 100, 24);
    press(&mut view, &mut app, &mut message, KeyCode::Char('n'));
    assert_eq!(view.focus, Focus::Notes);

    press(&mut view, &mut app, &mut message, KeyCode::Char('t'));
    assert!(!view.topics_hidden);
}

#[test]
fn long_url_is_shown_whole_over_several_lines() {
    let message = Message::default();
    let mut app = app();
    let url = format!("https://example.com/{}/end", "x".repeat(70));
    let mut p = app.selected().unwrap().clone();
    p.fields.url = url.clone();
    app.save_problem(Some(p.id), &p.fields).unwrap().fresh();

    let screen = render(&mut ProblemsView::default(), &app, &message, 100, 16);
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
    let (cols, rows) = (MAIN_MIN_COLS, MAIN_MIN_ROWS);
    for (c, r) in [(cols - 1, rows), (cols, rows - 1)] {
        let screen = render(
            &mut ProblemsView::default(),
            &app(),
            &Message::default(),
            c,
            r,
        );
        assert!(
            screen.starts_with("Terminal too small (min 40x8)"),
            "{c}x{r}"
        );
    }
    let screen = render(
        &mut ProblemsView::default(),
        &app(),
        &Message::default(),
        cols,
        rows,
    );
    assert!(screen.contains("╭─ Problems "), "it fits at the minimum");
}

#[test]
fn narrow_shows_only_the_list() {
    let message = Message::default();
    let app = app();
    let mut view = ProblemsView::default();
    let screen = render(&mut view, &app, &message, 79, 24);
    println!("{screen}");
    assert!(screen.contains("╭─ Problems "));
    assert!(!screen.contains("Details"));
    assert!(!screen.contains("Notes ("), "no notes panel either");
    assert!(screen.contains("+1"), "the topic column is still there");
    assert!(view.narrow);

    render(&mut view, &app, &message, 80, 24);
    assert!(!view.narrow, "side by side again from 80 columns");
}

#[test]
fn a_narrow_list_drops_the_topic_column() {
    let message = Message::default();
    let app = app();
    // The list is 2 columns narrower than the screen (its border).
    let cols = TOPIC_LIST_COLS as u16 + 2;
    let screen = render(&mut ProblemsView::default(), &app, &message, cols, 16);
    println!("{screen}");
    assert!(screen.contains("+1"), "wide enough for topics");

    let screen = render(&mut ProblemsView::default(), &app, &message, cols - 1, 16);
    println!("{screen}");
    assert!(!screen.contains("+1"), "no topic column");
    let row = screen.lines().find(|l| l.contains("Two Sum")).unwrap();
    assert!(row.contains("Two Sum") && row.contains("AOJ"), "{row}");

    // At the minimum width the name still has room.
    let screen = render(
        &mut ProblemsView::default(),
        &app,
        &message,
        MAIN_MIN_COLS,
        MAIN_MIN_ROWS,
    );
    println!("{screen}");
    assert!(screen.contains(" Graph walk "));
}

#[test]
fn keys_move_toggle_and_quit() {
    let mut message = Message::default();
    let mut app = app();
    let mut view = ProblemsView::default();
    render(&mut view, &app, &message, 100, 16); // sets list_rows for PageDown

    press(&mut view, &mut app, &mut message, KeyCode::Char('G'));
    assert_eq!(app.selected().unwrap().fields.name, "Zeta");
    press(&mut view, &mut app, &mut message, KeyCode::Char('k'));
    assert_eq!(app.selected().unwrap().fields.name, "Two Sum");
    assert!(app.selected().unwrap().fields.solved);

    press(&mut view, &mut app, &mut message, KeyCode::Char(' '));
    assert!(!app.selected().unwrap().fields.solved);

    press(&mut view, &mut app, &mut message, KeyCode::Char('s'));
    assert_eq!(app.filter().selection.status, FilterStatus::Unsolved);

    // Ctrl-Q is not q.
    let ctrl_q = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert_eq!(
        view.handle_key(&mut app, &mut message, ctrl_q),
        Outcome::Stay
    );
    let q = KeyEvent::from(KeyCode::Char('q'));
    assert_eq!(view.handle_key(&mut app, &mut message, q), Outcome::Quit);
}

#[test]
fn d_asks_to_confirm_only_with_a_selection() {
    let mut message = Message::default();
    let mut app = app();
    let mut view = ProblemsView::default();
    let d = KeyEvent::from(KeyCode::Char('d'));
    assert_eq!(
        view.handle_key(&mut app, &mut message, d),
        Outcome::Open(Modal::ConfirmDelete)
    );
    assert_eq!(app.problems().len(), 3, "nothing deleted before the answer");

    let mut empty = App::new(db::open_in_memory().unwrap()).unwrap();
    assert_eq!(view.handle_key(&mut empty, &mut message, d), Outcome::Stay);
}

#[test]
fn a_adds_and_e_edits_only_with_a_selection() {
    let mut message = Message::default();
    let mut app = app();
    let mut view = ProblemsView::default();
    let k = |c| KeyEvent::from(KeyCode::Char(c));
    assert_eq!(
        view.handle_key(&mut app, &mut message, k('a')),
        Outcome::Open(Modal::AddProblem)
    );
    assert_eq!(
        view.handle_key(&mut app, &mut message, k('e')),
        Outcome::Open(Modal::EditProblem)
    );
    let enter = KeyEvent::from(KeyCode::Enter);
    assert_eq!(
        view.handle_key(&mut app, &mut message, enter),
        Outcome::Open(Modal::EditProblem)
    );

    let mut empty = App::new(db::open_in_memory().unwrap()).unwrap();
    assert_eq!(
        view.handle_key(&mut empty, &mut message, k('a')),
        Outcome::Open(Modal::AddProblem)
    );
    assert_eq!(
        view.handle_key(&mut empty, &mut message, k('e')),
        Outcome::Stay
    );
}

#[test]
fn message_shown_in_red_at_the_right() {
    let mut message = Message::default();
    let app = app();
    message.error("Cannot save: oops".into());
    let screen = render(&mut ProblemsView::default(), &app, &message, 100, 16);
    let last = screen.lines().last().unwrap();
    assert!(last.starts_with("  a add"));
    assert!(last.trim_end().ends_with("Cannot save: oops"));

    // A message too long for the room left by the hints is cut.
    message.error("x".repeat(60));
    let screen = render(&mut ProblemsView::default(), &app, &message, 100, 16);
    let last = screen.lines().last().unwrap();
    assert!(last.contains("q quit") && last.contains("x…"));
}

/// `app()` plus two notes on "Graph walk" (the first row) and one on
/// nothing. Listed newest first: "BFS", "DFS".
fn app_with_notes() -> App {
    let mut app = app();
    let graph_walk = app.selected().unwrap().id;
    for (title, ids) in [
        ("Unlinked", vec![]),
        ("DFS", vec![graph_walk]),
        ("BFS", vec![graph_walk]),
    ] {
        let n = NoteFields {
            title: title.into(),
            problem_ids: ids.into_iter().collect(),
            ..NoteFields::default()
        };
        app.save_note(None, &n).unwrap().fresh();
    }
    app
}

#[test]
fn notes_panel_under_the_details() {
    let message = Message::default();
    let app = app_with_notes();
    let mut view = ProblemsView::default();
    let screen = render(&mut view, &app, &message, 100, 24);
    println!("{screen}");
    assert!(screen.contains("╭─ Notes (2) "));
    assert!(
        screen.contains("│  BFS") && screen.contains("│  DFS"),
        "no cursor yet"
    );
    assert!(!screen.contains("Unlinked"));
    assert!(screen.contains(" n focus ╯"), "how to get in");

    // Short terminal: no panel.
    let screen = render(&mut view, &app, &message, 100, 19);
    assert!(!screen.contains("Notes (2)"));
}

#[test]
fn n_moves_into_the_panel_and_back() {
    let mut message = Message::default();
    let mut app = app_with_notes();
    let mut view = ProblemsView::default();
    render(&mut view, &app, &message, 100, 24);

    press(&mut view, &mut app, &mut message, KeyCode::Char('n'));
    assert_eq!(view.focus, Focus::Notes);
    let screen = render(&mut view, &app, &message, 100, 24);
    println!("{screen}");
    assert!(screen.contains("│▸ BFS"));
    assert!(screen.contains("enter read   j/k move   esc back"));

    // j/k move in the panel, not in the problem list.
    press(&mut view, &mut app, &mut message, KeyCode::Char('j'));
    press(&mut view, &mut app, &mut message, KeyCode::Char('j')); // already the last
    assert_eq!(app.cursor(), 0);
    let dfs = app
        .notes()
        .iter()
        .find(|n| n.fields.title == "DFS")
        .unwrap()
        .id;
    let enter = KeyEvent::from(KeyCode::Enter);
    assert_eq!(
        view.handle_key(&mut app, &mut message, enter),
        Outcome::Open(Modal::ViewNote(dfs))
    );

    // q backs out of the panel; it does not quit.
    let q = KeyEvent::from(KeyCode::Char('q'));
    assert_eq!(view.handle_key(&mut app, &mut message, q), Outcome::Stay);
    assert_eq!(view.focus, Focus::List);
    press(&mut view, &mut app, &mut message, KeyCode::Char('n'));
    press(&mut view, &mut app, &mut message, KeyCode::Esc);
    assert_eq!(view.focus, Focus::List);
}

#[test]
fn n_without_notes_or_without_panel() {
    let mut message = Message::default();
    let mut app = app_with_notes();
    let mut view = ProblemsView::default();
    render(&mut view, &app, &message, 100, 24);

    app.move_cursor(1); // Two Sum: no notes
    let n = KeyEvent::from(KeyCode::Char('n'));
    assert_eq!(view.handle_key(&mut app, &mut message, n), Outcome::Stay);
    assert_eq!(view.focus, Focus::List);
    assert_eq!(message.text(), "This problem has no notes");
    assert_eq!(message.kind(), Some(Kind::Info));

    // Panel hidden: n asks for the notes directly.
    app.move_cursor(-1);
    render(&mut view, &app, &message, 100, 16);
    assert_eq!(
        view.handle_key(&mut app, &mut message, n),
        Outcome::Open(Modal::ChooseNote)
    );
    assert_eq!(view.focus, Focus::List);

    // Narrow: no panel however tall the screen is.
    render(&mut view, &app, &message, 60, 24);
    assert_eq!(
        view.handle_key(&mut app, &mut message, n),
        Outcome::Open(Modal::ChooseNote)
    );
}

#[test]
fn focus_follows_the_panel_when_resized() {
    let mut message = Message::default();
    let mut app = app_with_notes();
    for (cols, rows, focus, hint) in [
        (60, 24, Focus::Notes, "enter read"), // narrow, the panel under the details
        (60, 16, Focus::Details, "esc back"), // narrow, no room for the panel
        (100, 16, Focus::List, "a add"),      // side by side, no room for it
    ] {
        let mut view = ProblemsView::default();
        render(&mut view, &app, &message, 100, 24);
        press(&mut view, &mut app, &mut message, KeyCode::Char('n'));
        assert_eq!(view.focus, Focus::Notes);

        let screen = render(&mut view, &app, &message, cols, rows);
        println!("{screen}");
        assert_eq!(view.focus, focus, "{cols}x{rows}");
        let bar = screen.lines().last().unwrap();
        assert!(bar.contains(hint), "{cols}x{rows}: {bar}");
    }
}

#[test]
fn l_shows_the_details_only_when_narrow() {
    let mut message = Message::default();
    let mut app = app();
    let mut view = ProblemsView::default();

    render(&mut view, &app, &message, 100, 16);
    press(&mut view, &mut app, &mut message, KeyCode::Char('l'));
    assert_eq!(view.focus, Focus::List, "side by side: nothing to show");

    let screen = render(&mut view, &app, &message, 60, 16);
    assert!(screen.contains("l details"), "the hint, only when narrow");
    for code in [KeyCode::Char('l'), KeyCode::Right] {
        view.focus = Focus::List;
        press(&mut view, &mut app, &mut message, code);
        assert_eq!(view.focus, Focus::Details, "{code:?}");
    }
    let screen = render(&mut view, &app, &message, 60, 16);
    println!("{screen}");
    assert!(screen.contains("╭─ Details "));
    assert!(!screen.contains("╭─ Problems "), "the list is not shown");
    assert!(screen.contains("Graph walk") && screen.contains("Platform"));
    let bar = screen.lines().last().unwrap();
    assert!(bar.starts_with("  esc back   e edit"), "{bar}");
    assert!(bar.trim_end().ends_with("? help"), "{bar}");
}

#[test]
fn the_wide_bar_has_no_details_hint() {
    let screen = render(
        &mut ProblemsView::default(),
        &app(),
        &Message::default(),
        100,
        16,
    );
    assert!(!screen.contains("l details"));
}

#[test]
fn l_needs_a_selected_problem() {
    let mut message = Message::default();
    let mut app = App::new(db::open_in_memory().unwrap()).unwrap();
    let mut view = ProblemsView::default();
    render(&mut view, &app, &message, 60, 16);
    press(&mut view, &mut app, &mut message, KeyCode::Char('l'));
    assert_eq!(view.focus, Focus::List);
}

/// A view showing the details of the first problem on a 60x16 screen.
fn narrow_details(app: &mut App, message: &mut Message) -> ProblemsView {
    let mut view = ProblemsView::default();
    render(&mut view, app, message, 60, 16);
    press(&mut view, app, message, KeyCode::Char('l'));
    assert_eq!(view.focus, Focus::Details);
    view
}

#[test]
fn details_keys_move_between_problems_and_go_back() {
    let mut message = Message::default();
    let mut app = app();
    let mut view = narrow_details(&mut app, &mut message);

    press(&mut view, &mut app, &mut message, KeyCode::Char('j'));
    assert_eq!(app.cursor(), 1);
    let screen = render(&mut view, &app, &message, 60, 16);
    assert!(screen.contains("Two Sum"), "the next problem's details");
    press(&mut view, &mut app, &mut message, KeyCode::Down);
    assert_eq!(app.cursor(), 2);
    press(&mut view, &mut app, &mut message, KeyCode::Char('k'));
    press(&mut view, &mut app, &mut message, KeyCode::Up);
    assert_eq!(app.cursor(), 0);
    assert_eq!(view.focus, Focus::Details, "still in the details");

    for code in [
        KeyCode::Esc,
        KeyCode::Char('q'),
        KeyCode::Char('h'),
        KeyCode::Left,
    ] {
        view.focus = Focus::Details;
        let outcome = view.handle_key(&mut app, &mut message, KeyEvent::from(code));
        assert_eq!(outcome, Outcome::Stay, "{code:?} never quits");
        assert_eq!(view.focus, Focus::List, "{code:?}");
    }
}

#[test]
fn details_keys_edit_toggle_and_delete() {
    let mut message = Message::default();
    let mut app = app();
    let mut view = narrow_details(&mut app, &mut message);
    let mut outcome = |view: &mut ProblemsView, app: &mut App, code| {
        view.handle_key(app, &mut message, KeyEvent::from(code))
    };

    for code in [KeyCode::Char('e'), KeyCode::Enter] {
        let got = outcome(&mut view, &mut app, code);
        assert_eq!(got, Outcome::Open(Modal::EditProblem), "{code:?}");
    }
    let got = outcome(&mut view, &mut app, KeyCode::Char('d'));
    assert_eq!(got, Outcome::Open(Modal::ConfirmDelete));
    let got = outcome(&mut view, &mut app, KeyCode::Char('?'));
    assert_eq!(got, Outcome::Open(Modal::Help));

    assert!(!app.selected().unwrap().fields.solved);
    outcome(&mut view, &mut app, KeyCode::Char(' '));
    assert!(app.selected().unwrap().fields.solved);
    outcome(&mut view, &mut app, KeyCode::Char('t'));
    assert!(view.topics_hidden);
    assert_eq!(view.focus, Focus::Details);
}

#[test]
fn deleting_the_last_problem_goes_back_to_the_list() {
    let mut message = Message::default();
    let mut app = app();
    let mut view = narrow_details(&mut app, &mut message);
    while app.selected().is_some() {
        app.delete_selected().unwrap().fresh(); // what `open` does after "y"
    }
    let screen = render(&mut view, &app, &message, 60, 16);
    assert_eq!(view.focus, Focus::List);
    assert!(screen.contains("No problems match the filter."));
}

#[test]
fn details_go_beside_the_list_when_widened() {
    let mut message = Message::default();
    let mut app = app();
    let mut view = narrow_details(&mut app, &mut message);
    let screen = render(&mut view, &app, &message, 100, 16);
    assert_eq!(view.focus, Focus::List);
    assert!(screen.contains("╭─ Problems ") && screen.contains("╭─ Details "));
}

#[test]
fn narrow_details_show_the_notes_panel_when_tall() {
    let mut message = Message::default();
    let mut app = app_with_notes();
    let mut view = ProblemsView::default();
    render(&mut view, &app, &message, 60, 24);
    press(&mut view, &mut app, &mut message, KeyCode::Char('l'));
    let screen = render(&mut view, &app, &message, 60, 24);
    println!("{screen}");
    assert!(screen.contains("╭─ Details ") && screen.contains("╭─ Notes (2) "));

    // n into the panel; back out to the details, not the list.
    press(&mut view, &mut app, &mut message, KeyCode::Char('n'));
    assert_eq!(view.focus, Focus::Notes);
    press(&mut view, &mut app, &mut message, KeyCode::Esc);
    assert_eq!(view.focus, Focus::Details);

    // Short: no panel, n opens the notes in the popup.
    render(&mut view, &app, &message, 60, 16);
    let n = KeyEvent::from(KeyCode::Char('n'));
    assert_eq!(
        view.handle_key(&mut app, &mut message, n),
        Outcome::Open(Modal::ChooseNote)
    );
}

#[test]
fn the_details_help_lists_their_keys() {
    let mut message = Message::default();
    let mut app = app();
    let view = narrow_details(&mut app, &mut message);
    let min = (MAIN_MIN_COLS, MAIN_MIN_ROWS);
    let page = Page::new("Problem details", keymap::help_rows(DETAILS_KEYS), min);
    assert_eq!(view.help_page(), page);
    let screen = help::render(&page, 80, 24);
    println!("{screen}");
    assert!(screen.contains("next problem") && screen.contains("back to the list"));
}

#[test]
fn focus_returns_when_the_notes_are_gone() {
    let mut message = Message::default();
    let mut app = app_with_notes();
    let mut view = ProblemsView::default();
    render(&mut view, &app, &message, 100, 24);
    press(&mut view, &mut app, &mut message, KeyCode::Char('n'));
    while !app.notes().is_empty() {
        app.delete_selected_note().unwrap().fresh(); // as on the notes screen
    }
    press(&mut view, &mut app, &mut message, KeyCode::Char('j'));
    assert_eq!(view.focus, Focus::List);
    assert_eq!(app.cursor(), 1, "j moved the problem list");
}

#[test]
fn narrow_focus_returns_to_the_details_when_the_notes_are_gone() {
    let mut message = Message::default();
    let mut app = app_with_notes();
    let mut view = ProblemsView::default();
    render(&mut view, &app, &message, 60, 24);
    press(&mut view, &mut app, &mut message, KeyCode::Char('l'));
    render(&mut view, &app, &message, 60, 24);
    press(&mut view, &mut app, &mut message, KeyCode::Char('n'));
    assert_eq!(view.focus, Focus::Notes);
    while !app.notes().is_empty() {
        app.delete_selected_note().unwrap().fresh(); // as on the notes screen
    }
    press(&mut view, &mut app, &mut message, KeyCode::Char('j'));
    assert_eq!(view.focus, Focus::Details);
    assert_eq!(app.cursor(), 1, "j moved to the next problem");
}

#[test]
fn narrow_focus_returns_to_the_list_when_no_problem_is_left() {
    let mut message = Message::default();
    let mut app = app_with_notes();
    let mut view = ProblemsView::default();
    render(&mut view, &app, &message, 60, 24);
    press(&mut view, &mut app, &mut message, KeyCode::Char('l'));
    render(&mut view, &app, &message, 60, 24);
    press(&mut view, &mut app, &mut message, KeyCode::Char('n'));
    assert_eq!(view.focus, Focus::Notes);
    while app.selected().is_some() {
        app.delete_selected().unwrap().fresh();
    }
    let a = KeyEvent::from(KeyCode::Char('a'));
    assert_eq!(
        view.handle_key(&mut app, &mut message, a),
        Outcome::Open(Modal::AddProblem),
        "the list's keys"
    );
    assert_eq!(view.focus, Focus::List);
}

#[test]
fn s_reports_a_filter_that_cannot_be_saved() {
    let mut message = Message::default();
    let mut app = app();
    // The active filter is gone: storing its status fails.
    delete_stored_filter(&app, app.filter().id);
    let mut view = ProblemsView::default();
    press(&mut view, &mut app, &mut message, KeyCode::Char('s'));
    assert_eq!(app.filter().selection.status, FilterStatus::All);
    assert_eq!(
        message.text(),
        "Cannot save the filter: the filter no longer exists"
    );
}

#[test]
fn space_reports_a_problem_that_cannot_be_updated() {
    let mut message = Message::default();
    let mut app = app();
    // Listed, but not stored (deleted behind the app's back).
    delete_stored_problem(&app, app.problems()[0].id);
    let mut view = ProblemsView::default();
    press(&mut view, &mut app, &mut message, KeyCode::Char(' '));
    assert_eq!(
        message.text(),
        "Cannot update the problem: the problem no longer exists"
    );
}

#[test]
fn question_mark_opens_the_help_for_the_focused_part() {
    let mut message = Message::default();
    let mut app = app_with_notes();
    let mut view = ProblemsView::default();
    render(&mut view, &app, &message, 100, 24);
    let question = KeyEvent::from(KeyCode::Char('?'));
    let min = (MAIN_MIN_COLS, MAIN_MIN_ROWS);

    let outcome = view.handle_key(&mut app, &mut message, question);
    assert_eq!(outcome, Outcome::Open(Modal::Help));
    let list = Page::new("Problems", keymap::help_rows(LIST_KEYS), min);
    assert_eq!(view.help_page(), list);

    press(&mut view, &mut app, &mut message, KeyCode::Char('n'));
    let outcome = view.handle_key(&mut app, &mut message, question);
    assert_eq!(outcome, Outcome::Open(Modal::Help));
    let panel = Page::new("Notes panel", keymap::help_rows(PANEL_KEYS), min);
    assert_eq!(view.help_page(), panel);
}

#[test]
fn help_is_the_last_hint_at_80_columns() {
    let message = Message::default();
    let app = app();
    let screen = render(&mut ProblemsView::default(), &app, &message, 80, 16);
    let bar = screen.lines().last().unwrap();
    println!("{bar}");
    // Status "all": everything fits. With "unsolved", q quit would drop
    // out before ? help (the help lists it).
    assert!(bar.trim_end().ends_with("? help"), "{bar}");
    assert!(bar.contains("d delete"), "{bar}");
}

#[test]
fn the_help_lists_the_keys_the_bar_has_no_room_for() {
    let page = ProblemsView::default().help_page();
    let screen = help::render(&page, 80, 24);
    println!("{screen}");
    assert!(screen.contains("╭─ Keys · Problems "));
    assert!(screen.contains("hide / show topics"));
    let t = screen
        .lines()
        .find(|l| l.contains("hide / show topics"))
        .unwrap();
    assert!(t.contains("│  t "), "{t}");

    // At the minimum size it fits on the screen and scrolls.
    let screen = help::render(&page, MAIN_MIN_COLS, MAIN_MIN_ROWS);
    println!("{screen}");
    // At 40 columns there is no room for "rows 1–…", only the keys.
    assert!(screen.contains("╭─ Keys · Problems ") && screen.contains("j/k scroll"));
    assert!(
        screen.lines().any(|l| l.contains('╰')),
        "the bottom border shows"
    );
}
