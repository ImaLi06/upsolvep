//! The bottom bar of shortcuts: "a add   e edit   q quit", with the
//! message (an error or information) at the right.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};

use crate::ui::message::Message;
use crate::ui::render::text::{fit, width};
use crate::ui::theme::{ACCENT, DIM, bold, fg, message_style};

/// Draw the hints, and `message` (if not empty) right-aligned, never over
/// the hints.
pub fn draw(frame: &mut Frame, area: Rect, hints: &[(&str, &str)], message: &Message) {
    let cols = usize::from(area.width);
    let (line, end) = keybar(hints, cols);
    frame.render_widget(line, area);

    if let Some(kind) = message.kind() {
        let text = message.text();
        let x = cols.saturating_sub(width(text) + 2).max(end);
        let msg = fit(text, cols.saturating_sub(x + 1));
        let msg_area = Rect {
            x: area.x + x as u16,
            width: area.width.saturating_sub(x as u16),
            ..area
        };
        frame.render_widget(Line::styled(msg, message_style(kind)), msg_area);
    }
}

/// Columns between two hints.
const GAP: usize = 3;

/// The hints as one line: keys in the accent colour, labels dimmed. When
/// they do not fit in `cols` columns, the last hint stays and the ones
/// before it are left out from the right, instead of wrapping. Returns the
/// line and the columns it takes.
pub fn keybar(hints: &[(&str, &str)], cols: usize) -> (Line<'static>, usize) {
    let mut spans = vec![Span::raw("  ")];
    let mut x = 2;
    let Some((&last, rest)) = hints.split_last() else {
        return (Line::from(spans), x);
    };
    // The last hint is kept, so room for it is set aside first: it is the
    // way out (`q` / `esc`), and later `? help`, which lists the keys left
    // out here.
    for &hint in rest {
        if x + hint_width(hint) + GAP + hint_width(last) >= cols {
            break;
        }
        x += push_hint(&mut spans, hint);
    }
    if x + hint_width(last) < cols {
        x += push_hint(&mut spans, last);
    }
    (Line::from(spans), x)
}

/// Columns a hint takes without the gap after it: "key label".
fn hint_width((key, label): (&str, &str)) -> usize {
    width(key) + 1 + width(label)
}

/// Add a hint and the gap after it; returns the columns added.
fn push_hint(spans: &mut Vec<Span<'static>>, (key, label): (&str, &str)) -> usize {
    spans.push(Span::styled(key.to_string(), bold(ACCENT)));
    spans.push(Span::raw(" "));
    spans.push(Span::styled(label.to_string(), fg(DIM)));
    spans.push(Span::raw(" ".repeat(GAP)));
    hint_width((key, label)) + GAP
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(line: &Line) -> String {
        line.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn all_hints_are_shown_when_they_fit() {
        let hints = [("a", "add"), ("q", "quit")];
        let (line, end) = keybar(&hints, 80);
        assert_eq!(text(&line), "  a add   q quit   ");
        assert_eq!(end, 19);
    }

    #[test]
    fn a_narrow_bar_keeps_the_last_hint_and_drops_the_ones_before_it() {
        let hints = [("a", "add"), ("e", "edit"), ("d", "delete"), ("?", "help")];
        // All four end at column 2 + 8 + 9 + 11 + 6 = 36: one too many for
        // 36 columns, as a hint must end before the last column.
        let (line, _) = keybar(&hints, 36);
        assert_eq!(text(&line), "  a add   e edit   ? help   ");

        let (line, _) = keybar(&hints, 20);
        assert_eq!(text(&line), "  a add   ? help   ");

        let (line, _) = keybar(&hints, 10);
        assert_eq!(text(&line), "  ? help   ");
    }

    #[test]
    fn a_bar_too_narrow_for_the_last_hint_is_empty() {
        let (line, end) = keybar(&[("a", "add"), ("?", "help")], 8);
        assert_eq!(text(&line), "  ");
        assert_eq!(end, 2);
    }

    #[test]
    fn no_hints_give_an_empty_bar() {
        let (line, end) = keybar(&[], 80);
        assert_eq!(text(&line), "  ");
        assert_eq!(end, 2);
    }

    #[test]
    fn errors_are_red_and_information_is_not() {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;

        use crate::ui::theme::RED;

        let colour_of = |message: &Message| {
            let mut terminal = Terminal::new(TestBackend::new(40, 1)).unwrap();
            terminal
                .draw(|f| draw(f, f.area(), &[("q", "quit")], message))
                .unwrap();
            let buf = terminal.backend().buffer();
            let x = (0..40).find(|&x| buf[(x, 0)].symbol() == "S").unwrap();
            buf[(x, 0)].fg
        };
        let mut message = Message::default();
        message.error("Stop".into());
        assert_eq!(colour_of(&message), RED);
        message.clear();
        message.info("Saved".into());
        assert_ne!(colour_of(&message), RED);
    }
}
