//! Tests of `filter_view`.

use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::*;
use crate::app::testing::delete_stored_filter;
use crate::db;
use crate::model::FilterStatus;
use crate::ui::message::Kind;

fn app() -> App {
    App::new(db::open_in_memory().unwrap()).unwrap()
}

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::from(code)
}

#[test]
fn rows_are_categories_followed_by_their_topics() {
    let app = app();
    let fv = FilterView::new(&app);
    assert_eq!(fv.rows.len(), app.categories().len() + app.topics().len());
    let Row::Category(first) = fv.rows[0] else {
        panic!("starts with a category")
    };
    let Row::Topic(t) = fv.rows[1] else {
        panic!("then its topics")
    };
    assert_eq!(find(app.topics(), t).unwrap().category_id, first);
}

#[test]
fn edits_stay_on_the_copy_until_close() {
    let mut message = Message::default();
    let mut app = app();
    let mut fv = FilterView::new(&app);
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char(' '))); // tick the first category
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('s'))); // status: unsolved
    let Row::Category(cat) = fv.rows[0] else {
        unreachable!()
    };
    assert_eq!(fv.work.category_tick(app.topics(), cat), CategoryTick::Full);
    assert_eq!(fv.work.status, FilterStatus::Unsolved);
    assert!(
        !app.filter().selection.has_ticks(),
        "the active filter is untouched"
    );

    assert_eq!(
        fv.handle_key(&mut app, &mut message, key(KeyCode::Esc)),
        Step::Close
    );
    assert!(fv.close(&mut app, &mut message), "stored: it closes"); // what `run` does
    assert!(app.filter().selection.category_ids.contains(cat));
    assert_eq!(app.filter().selection.status, FilterStatus::Unsolved);
    assert!(message.is_empty());
}

/// A popup whose edits are rejected on write (a topic that does not
/// exist), after one Esc: still open.
fn failed_close() -> (App, Message, FilterView) {
    let mut message = Message::default();
    let mut app = app();
    let mut fv = FilterView::new(&app);
    fv.work.topic_ids.insert(db::testing::unknown());
    assert_eq!(
        fv.handle_key(&mut app, &mut message, key(KeyCode::Esc)),
        Step::Close
    );
    assert!(!fv.close(&mut app, &mut message), "stays open");
    (app, message, fv)
}

#[test]
fn close_that_cannot_store_keeps_the_popup_and_the_edits() {
    let (app, message, mut fv) = failed_close();
    assert!(fv.work.topic_ids.contains(db::testing::unknown()));
    assert!(!app.filter().selection.has_ticks(), "nothing stored");
    assert_eq!(
        message.text(),
        "Cannot save the filter: the filter refers to something that no longer exists"
    );
    assert_eq!(message.kind(), Some(Kind::Error));
    let screen = render(&mut fv, &app, &message);
    assert!(screen.contains("esc discard"), "{screen}");
}

#[test]
fn any_close_key_again_after_a_failed_close_discards() {
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    for close in [
        key(KeyCode::Esc),
        key(KeyCode::Char('q')),
        key(KeyCode::Char('f')),
        ctrl_c,
    ] {
        let (mut app, mut message, mut fv) = failed_close();
        message.clear(); // what `run` does on every key
        assert_eq!(
            fv.handle_key(&mut app, &mut message, close),
            Step::Close,
            "{close:?}"
        );
        assert!(fv.close(&mut app, &mut message), "closes on {close:?}");
        assert!(!app.filter().selection.has_ticks(), "nothing stored");
        assert_eq!(message.text(), "The filter changes were discarded");
        assert_eq!(message.kind(), Some(Kind::Info));
    }
}

#[test]
fn close_keys_need_no_ctrl_or_alt() {
    let mut message = Message::default();
    let mut app = app();
    let mut fv = FilterView::new(&app);
    let with = |c, m| KeyEvent::new(KeyCode::Char(c), m);
    for c in ['q', 'f'] {
        assert_eq!(
            fv.handle_key(&mut app, &mut message, key(KeyCode::Char(c))),
            Step::Close
        );
        for m in [KeyModifiers::CONTROL, KeyModifiers::ALT] {
            assert_eq!(
                fv.handle_key(&mut app, &mut message, with(c, m)),
                Step::Stay,
                "{m:?}-{c}"
            );
        }
    }
    let ctrl_c = with('c', KeyModifiers::CONTROL);
    assert_eq!(fv.handle_key(&mut app, &mut message, ctrl_c), Step::Close);
}

#[test]
fn ctrl_key_after_a_failed_close_tries_again() {
    let (mut app, mut message, mut fv) = failed_close();
    let ctrl_q = KeyEvent::new(KeyCode::Char('q'), KeyModifiers::CONTROL);
    assert_eq!(fv.handle_key(&mut app, &mut message, ctrl_q), Step::Stay);
    assert!(!fv.close_failed);
}

#[test]
fn another_key_after_a_failed_close_tries_again() {
    let (mut app, mut message, mut fv) = failed_close();
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('j')));
    assert!(render(&mut fv, &app, &message).contains("esc close"));
    message.clear();
    assert!(
        !fv.close(&mut app, &mut message),
        "tried to store again, and failed"
    );
    assert!(message.text().starts_with("Cannot save the filter"));
}

#[test]
fn cursor_moves_in_the_focused_column() {
    let mut message = Message::default();
    let mut app = app();
    let mut fv = FilterView::new(&app);
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('G')));
    assert_eq!(fv.row, fv.rows.len() - 1);
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('g')));
    assert_eq!(fv.row, 0);

    fv.handle_key(&mut app, &mut message, key(KeyCode::Tab)); // to the saved filters
    assert!(fv.right);
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('j'))); // only Default: stays
    assert_eq!((fv.row, fv.saved), (0, 0));
    // Space does nothing on the right.
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char(' ')));
    assert!(!fv.work.has_ticks());
}

#[test]
fn activate_stores_edits_then_switches() {
    let mut message = Message::default();
    let mut app = app();
    let solved = Selection {
        status: FilterStatus::Solved,
        ..Selection::default()
    };
    app.save_filter_as(&solved, "Done").unwrap().fresh();
    let mut fv = FilterView::new(&app);
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char(' '))); // edit the default

    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('l')));
    fv.handle_key(&mut app, &mut message, key(KeyCode::Down)); // "Done"
    fv.handle_key(&mut app, &mut message, key(KeyCode::Enter));

    assert_eq!(app.filter().name, "Done");
    assert_eq!(fv.work.status, FilterStatus::Solved, "now editing Done");
    // Back to the default: it kept the edits made before switching.
    app.activate_filter(app.default_filter_id()).unwrap();
    assert!(app.filter().selection.has_ticks());
}

/// A saved filter listed in the app but not stored (deleted behind its
/// back), and a popup with the cursor on it in the right column.
fn app_with_missing_filter() -> (App, FilterView) {
    let mut message = Message::default();
    let mut app = app();
    let id = app
        .save_filter_as(&Selection::default(), "Gone")
        .unwrap()
        .fresh();
    delete_stored_filter(&app, id);
    let mut fv = FilterView::new(&app);
    fv.handle_key(&mut app, &mut message, key(KeyCode::Tab));
    fv.handle_key(&mut app, &mut message, key(KeyCode::Down));
    (app, fv)
}

#[test]
fn activate_keeps_edits_that_cannot_be_stored() {
    let mut message = Message::default();
    let mut app = app();
    app.save_filter_as(&Selection::default(), "Mine")
        .unwrap()
        .fresh();
    let mut fv = FilterView::new(&app);
    fv.work.topic_ids.insert(db::testing::unknown()); // rejected on write
    let edited = fv.work.clone();
    fv.handle_key(&mut app, &mut message, key(KeyCode::Tab));
    fv.handle_key(&mut app, &mut message, key(KeyCode::Down)); // "Mine"
    fv.handle_key(&mut app, &mut message, key(KeyCode::Enter));

    assert!(app.filter().is_default, "still on the default");
    assert_eq!(fv.work, edited, "the edits are kept");
    assert_eq!(
        message.text(),
        "Cannot save the filter: the filter refers to something that no longer exists"
    );
}

#[test]
fn activate_of_a_missing_filter_keeps_the_copy() {
    let mut message = Message::default();
    let (mut app, mut fv) = app_with_missing_filter();
    fv.work.status = FilterStatus::Solved; // stored on the default first
    fv.handle_key(&mut app, &mut message, key(KeyCode::Enter));
    assert!(app.filter().is_default);
    assert_eq!(fv.work.status, FilterStatus::Solved);
    assert_eq!(
        message.text(),
        "Cannot load the filter: the filter no longer exists"
    );
}

#[test]
fn delete_of_a_missing_filter_says_so() {
    let mut message = Message::default();
    let (mut app, mut fv) = app_with_missing_filter();
    fv.delete_selected(&mut app, &mut message); // what `run` does after "y"
    assert_eq!(fv.saved, 1, "the cursor stays");
    assert_eq!(
        message.text(),
        "Cannot delete the filter: the filter no longer exists"
    );
}

#[test]
fn delete_of_the_active_filter_that_cannot_switch_keeps_everything() {
    let mut message = Message::default();
    let mut app = app();
    app.save_filter_as(&Selection::default(), "Mine")
        .unwrap()
        .fresh();
    let mut fv = FilterView::new(&app);
    fv.handle_key(&mut app, &mut message, key(KeyCode::Tab));
    fv.handle_key(&mut app, &mut message, key(KeyCode::Down));
    fv.handle_key(&mut app, &mut message, key(KeyCode::Enter)); // activate "Mine"
    fv.work.status = FilterStatus::Solved; // an edit not stored yet
    delete_stored_filter(&app, app.default_filter_id()); // the default cannot load

    fv.delete_selected(&mut app, &mut message); // what `run` does after "y"
    assert_eq!(app.filter().name, "Mine", "still active");
    assert_eq!(fv.saved, 1, "the cursor stays");
    assert_eq!(fv.work.status, FilterStatus::Solved, "the edit is kept");
    assert_eq!(
        message.text(),
        "Cannot delete the filter: the default filter cannot be loaded: \
         the filter no longer exists"
    );
}

#[test]
fn x_deletes_saved_filters_but_never_the_default() {
    let mut message = Message::default();
    let mut app = app();
    app.save_filter_as(&Selection::default(), "Tmp")
        .unwrap()
        .fresh();
    let mut fv = FilterView::new(&app);
    fv.handle_key(&mut app, &mut message, key(KeyCode::Tab));

    assert_eq!(
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char('x'))),
        Step::Stay
    );
    assert_eq!(message.text(), "The default filter cannot be deleted");
    assert_eq!(message.kind(), Some(Kind::Error));

    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('j')));
    fv.handle_key(&mut app, &mut message, key(KeyCode::Enter)); // activate "Tmp"
    assert_eq!(
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char('x'))),
        Step::ConfirmDelete
    );
    fv.delete_selected(&mut app, &mut message); // what `run` does after "y"
    assert!(app.saved_filters().is_empty());
    assert_eq!(
        app.filter().id,
        app.default_filter_id(),
        "back to the default"
    );
    assert_eq!(fv.saved, 0);
}

/// Text of a 90x24 screen with the popup drawn on it.
fn render(fv: &mut FilterView, app: &App, message: &Message) -> String {
    let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
    terminal.draw(|f| fv.draw(f, app, message)).unwrap();
    let buf = terminal.backend().buffer();
    let screen: Vec<String> = (0..24)
        .map(|y| (0..90).map(|x| buf[(x, y)].symbol()).collect())
        .collect();
    println!("{}", screen.join("\n"));
    screen.join("\n")
}

#[test]
fn says_too_small_below_its_minimum() {
    let app = app();
    let message = Message::default();
    let mut fv = FilterView::new(&app);
    let (cols, rows) = POPUP_MIN;
    let mut terminal = Terminal::new(TestBackend::new(cols, rows - 1)).unwrap();
    terminal.draw(|f| fv.draw(f, &app, &message)).unwrap();
    let buf = terminal.backend().buffer();
    let first: String = (0..cols).map(|x| buf[(x, 0)].symbol()).collect();
    assert!(first.starts_with(&format!("Terminal too small (min {cols}x{rows})")));
}

#[test]
fn keeps_esc_in_the_hints_at_its_minimum_width() {
    let message = Message::default();
    let app = app();
    let mut fv = FilterView::new(&app);
    let (cols, rows) = POPUP_MIN;
    let text_of = |fv: &mut FilterView| {
        let mut terminal = Terminal::new(TestBackend::new(cols, rows)).unwrap();
        terminal.draw(|f| fv.draw(f, &app, &message)).unwrap();
        let buf = terminal.backend().buffer();
        let lines: Vec<String> = (0..rows)
            .map(|y| (0..cols).map(|x| buf[(x, y)].symbol()).collect())
            .collect();
        println!("{}", lines.join("\n"));
        lines.join("\n")
    };

    let text = text_of(&mut fv);
    assert!(text.contains("Topics") && text.contains("Saved filters"));
    assert!(text.contains("space tick") && text.contains("esc close"));
    fv.right = true;
    let text = text_of(&mut fv);
    assert!(text.contains("enter activate") && text.contains("esc close"));
}

#[test]
fn the_saved_filters_heading_stays_inside_the_popup() {
    let message = Message::default();
    let app = app();
    let mut fv = FilterView::new(&app);
    let (cols, rows) = POPUP_MIN;
    let mut terminal = Terminal::new(TestBackend::new(cols, rows)).unwrap();
    terminal.draw(|f| fv.draw(f, &app, &message)).unwrap();
    let buf = terminal.backend().buffer();
    let y = (0..rows)
        .find(|&y| {
            let row: String = (0..cols).map(|x| buf[(x, y)].symbol()).collect();
            row.contains("Saved filters")
        })
        .unwrap();
    let border = (0..cols)
        .rev()
        .find(|&x| buf[(x, y)].symbol() == "│")
        .unwrap();
    // The border keeps its own style, and the screen beside it none.
    assert_eq!(buf[(border, y)].style(), buf[(border, y + 1)].style());
    assert_eq!(
        buf[(border + 1, y)].style(),
        buf[(border + 1, y + 1)].style()
    );
}

#[test]
fn draws_status_tree_and_saved_filters() {
    let message = Message::default();
    let app = app();
    let mut fv = FilterView::new(&app);
    fv.work.toggle_topic(app.topics(), &app.topics()[0]); // category becomes [-]

    let text = render(&mut fv, &app, &message);

    assert!(text.contains("╭─ Filter: Default "));
    assert!(text.contains("Status  ‹ all ›"));
    assert!(text.contains("Topics") && text.contains("│  Saved filters"));
    // The cursor starts on the first category.
    assert!(text.contains("│ ▸ [-] "), "a partly ticked category");
    assert!(text.contains("│       [x] "), "the ticked topic");
    assert!(text.contains("│   ● Default"), "the active filter");
    assert!(text.contains("space tick   / search   s status   tab saved"));
}

#[test]
fn tree_rows_fill_the_column_but_one() {
    let app = app();
    let mut fv = FilterView::new(&app);
    fv.work.toggle_topic(app.topics(), &app.topics()[0]); // [x] and [-] rows too
    let cols = 14; // a few columns for each name
    for i in 0..fv.rows.len() {
        let line = row_line(false, fv.tree_line(&app, i, cols));
        assert_eq!(line.width(), cols - 1, "row {i}");
    }
}

fn type_text(fv: &mut FilterView, app: &mut App, message: &mut Message, text: &str) {
    for c in text.chars() {
        fv.handle_key(app, message, key(KeyCode::Char(c)));
    }
}

/// The rows shown, in order.
fn shown(fv: &FilterView) -> Vec<Row> {
    fv.visible.iter().map(|&i| fv.rows[i]).collect()
}

/// The row under the cursor.
fn cursor_row(fv: &FilterView) -> Option<Row> {
    fv.visible.get(fv.row).map(|&i| fv.rows[i])
}

#[test]
fn search_shows_matching_topics_under_their_category() {
    let mut message = Message::default();
    let mut app = app();
    let mut fv = FilterView::new(&app);
    let target = app.topics().last().unwrap().clone();
    let query = target.name.to_lowercase();

    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('/')));
    assert!(fv.searching);
    type_text(&mut fv, &mut app, &mut message, &target.name.to_uppercase()); // case ignored

    let rows = shown(&fv);
    assert!(rows.contains(&Row::Topic(target.id)));
    assert!(rows.len() < fv.rows.len(), "some rows are hidden");
    let mut category = None;
    for row in &rows {
        match *row {
            Row::Category(id) => category = Some(id),
            Row::Topic(id) => {
                let t = find(app.topics(), id).unwrap();
                assert_eq!(Some(t.category_id), category, "under its category");
                let cat = find(app.categories(), t.category_id).unwrap();
                assert!(
                    t.name.to_lowercase().contains(&query)
                        || cat.name.to_lowercase().contains(&query)
                );
            }
        }
    }
    assert_eq!(fv.row, 0, "the cursor goes to the first row shown");
}

#[test]
fn a_matching_category_shows_all_its_topics() {
    let mut message = Message::default();
    let mut app = app();
    let mut fv = FilterView::new(&app);
    let cat = app.categories()[0].clone();

    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('/')));
    type_text(&mut fv, &mut app, &mut message, &cat.name);

    let rows = shown(&fv);
    assert!(rows.contains(&Row::Category(cat.id)));
    for t in app.topics().iter().filter(|t| t.category_id == cat.id) {
        assert!(rows.contains(&Row::Topic(t.id)), "{}", t.name);
    }
}

#[test]
fn keys_are_typed_while_searching() {
    let mut message = Message::default();
    let mut app = app();
    let mut fv = FilterView::new(&app);
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('/')));
    for c in ['j', 's', ' ', 'q', 'f', 'x', 'n'] {
        assert_eq!(
            fv.handle_key(&mut app, &mut message, key(KeyCode::Char(c))),
            Step::Stay
        );
    }
    assert_eq!(fv.query.text(), "js qfxn");
    assert_eq!(
        fv.work,
        app.filter().selection,
        "nothing ticked, same status"
    );
}

#[test]
fn esc_clears_the_search_before_closing() {
    let mut message = Message::default();
    let mut app = app();
    let mut fv = FilterView::new(&app);
    let target = app.topics().last().unwrap().clone();

    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('/')));
    type_text(&mut fv, &mut app, &mut message, &target.name);
    // Esc while typing clears the search too.
    assert_eq!(
        fv.handle_key(&mut app, &mut message, key(KeyCode::Esc)),
        Step::Stay
    );
    assert!(!fv.searching);
    assert_eq!(fv.visible.len(), fv.rows.len());

    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('/')));
    type_text(&mut fv, &mut app, &mut message, &target.name);
    fv.handle_key(&mut app, &mut message, key(KeyCode::Enter)); // done typing
    assert!(!fv.searching && fv.is_filtered());
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('G')));
    assert_eq!(cursor_row(&fv), Some(Row::Topic(target.id)));

    assert_eq!(
        fv.handle_key(&mut app, &mut message, key(KeyCode::Esc)),
        Step::Stay
    );
    assert_eq!(fv.visible.len(), fv.rows.len(), "all rows again");
    assert_eq!(cursor_row(&fv), Some(Row::Topic(target.id)), "same row");
    assert_eq!(
        fv.handle_key(&mut app, &mut message, key(KeyCode::Esc)),
        Step::Close
    );

    // Ctrl-C closes at once, even while typing.
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('/')));
    let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
    assert_eq!(fv.handle_key(&mut app, &mut message, ctrl_c), Step::Close);
}

#[test]
fn q_and_f_close_while_filtered() {
    let mut message = Message::default();
    let mut app = app();
    let mut fv = FilterView::new(&app);
    let name = app.topics()[0].name.clone();
    for close in ['q', 'f'] {
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char('/')));
        type_text(&mut fv, &mut app, &mut message, &name);
        fv.handle_key(&mut app, &mut message, key(KeyCode::Enter));
        assert!(fv.is_filtered());
        assert_eq!(
            fv.handle_key(&mut app, &mut message, key(KeyCode::Char(close))),
            Step::Close,
            "{close}"
        );
        fv.handle_key(&mut app, &mut message, key(KeyCode::Esc)); // clear for the next round
    }
}

#[test]
fn esc_that_clears_the_search_after_a_failed_close_tries_again() {
    let (mut app, mut message, mut fv) = failed_close();
    let name = app.topics()[0].name.clone();
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('/')));
    type_text(&mut fv, &mut app, &mut message, &name);
    assert!(!fv.close_failed, "typing is another key");
    fv.handle_key(&mut app, &mut message, key(KeyCode::Enter));

    // A close that fails again while filtered: Esc says it clears the
    // search, and the discard warning moves to q.
    assert_eq!(
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char('q'))),
        Step::Close
    );
    assert!(!fv.close(&mut app, &mut message));
    let screen = render(&mut fv, &app, &message);
    assert!(screen.contains("q discard   space tick"), "{screen}");
    assert!(screen.contains("esc clear"), "{screen}");

    message.clear();
    assert_eq!(
        fv.handle_key(&mut app, &mut message, key(KeyCode::Esc)),
        Step::Stay
    );
    assert!(!fv.is_filtered() && !fv.close_failed);
    // So the next Esc tries to store again instead of discarding.
    assert_eq!(
        fv.handle_key(&mut app, &mut message, key(KeyCode::Esc)),
        Step::Close
    );
    assert!(!fv.close(&mut app, &mut message));
    assert!(message.text().starts_with("Cannot save the filter"));
}

#[test]
fn ticks_survive_the_search() {
    let mut message = Message::default();
    let mut app = app();
    let mut fv = FilterView::new(&app);
    let target = app.topics().last().unwrap().clone();

    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('/')));
    type_text(&mut fv, &mut app, &mut message, &target.name);
    fv.handle_key(&mut app, &mut message, key(KeyCode::Enter));
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('G')));
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char(' '))); // tick it
    fv.handle_key(&mut app, &mut message, key(KeyCode::Esc)); // clear the search
    assert!(fv.work.topic_ticked(&target));

    // Ticking a category while filtered ticks its hidden topics too.
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('/')));
    type_text(&mut fv, &mut app, &mut message, &target.name);
    fv.handle_key(&mut app, &mut message, key(KeyCode::Enter));
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('g')));
    let Some(Row::Category(cat)) = cursor_row(&fv) else {
        panic!("the topic's category comes first")
    };
    fv.handle_key(&mut app, &mut message, key(KeyCode::Char(' ')));
    assert_eq!(fv.work.category_tick(app.topics(), cat), CategoryTick::Full);
}

#[test]
fn draws_the_search_and_no_matches_at_its_minimum() {
    let mut message = Message::default();
    let mut app = app();
    let mut fv = FilterView::new(&app);
    let (cols, rows) = POPUP_MIN;
    let text_of = |fv: &mut FilterView, app: &App, message: &Message| {
        let mut terminal = Terminal::new(TestBackend::new(cols, rows)).unwrap();
        terminal.draw(|f| fv.draw(f, app, message)).unwrap();
        let buf = terminal.backend().buffer();
        let lines: Vec<String> = (0..rows)
            .map(|y| (0..cols).map(|x| buf[(x, y)].symbol()).collect())
            .collect();
        println!("{}", lines.join("\n"));
        lines.join("\n")
    };

    fv.handle_key(&mut app, &mut message, key(KeyCode::Char('/')));
    type_text(&mut fv, &mut app, &mut message, "zzzz");
    let text = text_of(&mut fv, &app, &message);
    assert!(text.contains("Topics  / zzzz"));
    assert!(text.contains("No matches"));
    assert!(text.contains("enter done   esc clear"));

    // Done typing: the search stays shown, and Esc says it clears it.
    fv.handle_key(&mut app, &mut message, key(KeyCode::Enter));
    let text = text_of(&mut fv, &app, &message);
    assert!(text.contains("Topics  / zzzz"));
    assert!(text.contains("esc clear"));
    assert_eq!(
        fv.handle_key(&mut app, &mut message, key(KeyCode::Char(' '))),
        Step::Stay,
        "nothing to tick"
    );
    assert_eq!(fv.work, app.filter().selection);
}
