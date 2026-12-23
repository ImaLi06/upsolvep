//! Tests of `note_editor`.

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
    assert!(app.notes().is_empty());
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
    assert_eq!(app.notes().len(), 1);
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
    let p = crate::model::ProblemFields::named(name, app.platforms()[0].id);
    app.save_problem(None, &p).unwrap().fresh();
    app.selected().unwrap().id
}

#[test]
fn links_are_saved_and_count_as_changes() {
    let mut message = Message::default();
    let mut app = app();
    let problem_id = add_problem(&mut app, "Two Sum");
    let topic_id = app.topics()[0].id;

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
    assert!(app.problems().is_empty());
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
    ed.topic_ids = [app.topics()[0].id, app.topics()[1].id]
        .into_iter()
        .collect();
    ed.problem_ids = [problem_id].into_iter().collect();
    ed.focus = Focus::Problems;

    let screen = render(&mut ed, &app, &message, 60, 12);
    println!("{screen}");
    let topics = format!(
        "│   Topics    {}, {}",
        app.topics()[0].name,
        app.topics()[1].name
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
