//! Tests of `problem_form`.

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
    assert_eq!(form.p.platform_id, app.platforms()[0].id);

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
    let last = app.platforms().last().unwrap().id;
    assert_ne!(last, app.platforms()[0].id, "the seed has two platforms");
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
    assert!(app.problems().is_empty());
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

    assert_eq!(app.problems().len(), 1);
    let p = &app.problems()[0];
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
        fields: ProblemFields::named("Gone", app.platforms()[0].id),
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
    let n = app.platforms().len();
    let mut form = ProblemForm::new(&app, None);
    form.field = Field::Platform;

    form.handle_key(&mut app, &mut message, key(KeyCode::Char('h'))); // first -> last
    assert_eq!(form.p.platform_id, app.platforms()[n - 1].id);
    form.handle_key(&mut app, &mut message, key(KeyCode::Right)); // last -> first
    assert_eq!(form.p.platform_id, app.platforms()[0].id);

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
}

#[test]
fn esc_without_changes_closes() {
    let mut message = Message::default();
    let mut app = app();
    let mut form = ProblemForm::new(&app, None);
    assert_eq!(
        form.handle_key(&mut app, &mut message, key(KeyCode::Esc)),
        Step::Close { saved: false }
    );
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert_eq!(
        form.handle_key(&mut app, &mut message, ctrl_c),
        Step::Close { saved: false }
    );
}

#[test]
fn esc_with_changes_asks() {
    let mut message = Message::default();
    let mut app = app();
    let platform = app.platforms()[0].id;
    app.save_problem(None, &ProblemFields::named("A", platform))
        .unwrap()
        .fresh();
    let existing = app.selected().cloned();
    assert!(existing.is_some(), "the changes are to a stored problem");
    let esc = key(KeyCode::Esc);
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);

    // One change per kind of field.
    type Change = fn(&mut ProblemForm, &App);
    let changes: [(&str, Change); 6] = [
        ("name", |f, _| f.name = TextInput::new("B")),
        ("url", |f, _| f.url = TextInput::new("https://x.y")),
        ("platform", |f, app| f.cycle_platform(app, 1)),
        ("status", |f, _| f.p.solved = true),
        ("topics", |f, app| {
            f.p.topic_ids.insert(app.topics()[0].id);
        }),
        ("contest", |f, _| {
            f.p.contest_id = Some(db::testing::unknown())
        }),
    ];
    for (what, change) in changes {
        let mut form = ProblemForm::new(&app, existing.clone());
        change(&mut form, &app);
        for k in [esc, ctrl_c] {
            assert_eq!(
                form.handle_key(&mut app, &mut message, k),
                Step::AskUnsaved,
                "{what}"
            );
        }
    }
    assert_eq!(app.problems()[0].fields.name, "A", "nothing was saved");
}

#[test]
fn text_typed_and_erased_is_not_a_change() {
    let mut message = Message::default();
    let mut app = app();
    let mut form = ProblemForm::new(&app, None);
    type_text(&mut form, &mut app, &mut message, "ab");
    for _ in 0..2 {
        form.handle_key(&mut app, &mut message, key(KeyCode::Backspace));
    }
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
    assert!(app.contests().is_empty());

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
    let ContestStep::Done(Some(id)) = form.handle_key(&mut app, &mut message, key(KeyCode::Enter))
    else {
        panic!("Enter on the last field saves");
    };
    let created = find(app.contests(), id).unwrap();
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
    assert_eq!(app.contests().len(), 1);
}

#[test]
fn contest_form_esc_asks_only_with_text() {
    let mut message = Message::default();
    let mut app = app();
    let esc = key(KeyCode::Esc);
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);

    let mut form = ContestForm::default();
    for k in [esc, ctrl_c] {
        assert_eq!(
            form.handle_key(&mut app, &mut message, k),
            ContestStep::Done(None)
        );
    }

    for field in [C_NAME, C_YEAR, C_URL] {
        let mut form = ContestForm {
            field,
            ..Default::default()
        };
        form.handle_key(&mut app, &mut message, key(KeyCode::Char('1')));
        for k in [esc, ctrl_c] {
            assert_eq!(
                form.handle_key(&mut app, &mut message, k),
                ContestStep::AskUnsaved,
                "field {field}"
            );
        }
        // Erased again: nothing to lose.
        form.handle_key(&mut app, &mut message, key(KeyCode::Backspace));
        assert_eq!(
            form.handle_key(&mut app, &mut message, esc),
            ContestStep::Done(None)
        );
    }
    assert!(app.contests().is_empty(), "nothing was created");
}

#[test]
fn contest_form_draws_its_keys() {
    let message = Message::default();
    let mut form = ContestForm::default();
    let text = screen(|f| form.draw(f, &message));
    assert!(text.contains("tab next   ^s / enter save   esc close"));
}

#[test]
fn year_parsing() {
    assert_eq!(parse_year("2024"), Some(2024));
    // Both ends of `YEARS` are accepted.
    assert_eq!(parse_year("1"), Some(1));
    assert_eq!(parse_year("9999"), Some(9999));
    for bad in ["", "0", "10000", "-5", "20x4", " 2024"] {
        assert_eq!(parse_year(bad), None, "{bad:?}");
    }
}

/// Draw `form` on a fake 100x24 terminal and return its text.
fn draw(form: &mut ProblemForm, app: &App, message: &Message) -> String {
    screen(|f| form.draw(f, app, message))
}

/// Run `draw_frame` on a fake 100x24 terminal and return its text, one line
/// per row.
fn screen(draw_frame: impl FnOnce(&mut Frame)) -> String {
    let mut terminal = Terminal::new(TestBackend::new(100, 24)).unwrap();
    terminal.draw(draw_frame).unwrap();
    let buf = terminal.backend().buffer();
    let rows: Vec<String> = (0..24)
        .map(|y| (0..100).map(|x| buf[(x, y)].symbol()).collect())
        .collect();
    let text = rows.join("\n");
    println!("{text}");
    text
}

#[test]
fn edit_form_says_edit() {
    let message = Message::default();
    let mut app = app();
    let platform = app.platforms()[0].id;
    app.save_problem(None, &ProblemFields::named("A", platform))
        .unwrap()
        .fresh();
    let mut form = ProblemForm::new(&app, app.selected().cloned());
    assert!(draw(&mut form, &app, &message).contains("╭─ Edit problem "));
}

#[test]
fn says_too_small_below_its_minimum() {
    let app = app();
    let message = Message::default();
    let mut form = ProblemForm::new(&app, None);
    let (cols, rows) = POPUP_MIN;
    let mut terminal = Terminal::new(TestBackend::new(cols - 1, rows)).unwrap();
    terminal.draw(|f| form.draw(f, &app, &message)).unwrap();
    let buf = terminal.backend().buffer();
    let first: String = (0..cols - 1).map(|x| buf[(x, 0)].symbol()).collect();
    assert!(first.starts_with(&format!("Terminal too small (min {cols}x{rows})")));
}

#[test]
fn fits_its_minimum_size() {
    let app = app();
    let mut message = Message::default();
    message.error("Some error".into());
    let mut form = ProblemForm::new(&app, None);
    form.field = Field::Platform;
    let (cols, rows) = POPUP_MIN;
    let mut terminal = Terminal::new(TestBackend::new(cols, rows)).unwrap();
    terminal.draw(|f| form.draw(f, &app, &message)).unwrap();
    let buf = terminal.backend().buffer();
    let text: Vec<String> = (0..rows)
        .map(|y| (0..cols).map(|x| buf[(x, y)].symbol()).collect())
        .collect();
    let text = text.join("\n");
    println!("{text}");
    assert!(text.contains("╭─ New problem "));
    assert!(text.contains("› Platform  ‹ AOJ ›") && text.contains("(←/→)"));
    assert!(text.contains("  Status    ○ unsolved"));
    assert!(text.contains("Some error"));
    assert!(text.contains("tab next   enter pick   ^s save   esc close"));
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
    assert!(text.contains("tab next   enter pick   ^s save   esc close"));
}
