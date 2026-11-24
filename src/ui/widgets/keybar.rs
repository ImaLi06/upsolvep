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

/// The hints as one line: keys in the accent colour, labels dimmed. Hints
/// that do not fit in `cols` columns are left out instead of wrapping.
/// Returns the line and the columns it takes.
pub fn keybar(hints: &[(&str, &str)], cols: usize) -> (Line<'static>, usize) {
    let mut spans = vec![Span::raw("  ")];
    let mut x = 2;
    for &(key, label) in hints {
        let (kw, lw) = (width(key), width(label));
        if x + kw + 1 + lw >= cols {
            break;
        }
        spans.push(Span::styled(key.to_string(), bold(ACCENT)));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(label.to_string(), fg(DIM)));
        spans.push(Span::raw("   "));
        x += kw + 1 + lw + 3;
    }
    (Line::from(spans), x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(line: &Line) -> String {
        line.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn hints_that_do_not_fit_are_left_out() {
        let hints = [("a", "add"), ("q", "quit")];
        let (line, end) = keybar(&hints, 80);
        assert_eq!(text(&line), "  a add   q quit   ");
        assert_eq!(end, 19);

        let (line, _) = keybar(&hints, 10);
        assert_eq!(text(&line), "  a add   ");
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
