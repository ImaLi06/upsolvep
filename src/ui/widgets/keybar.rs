//! The bottom bar of shortcuts: "a add   e edit   q quit", with the
//! message (an error) at the right.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};

use crate::ui::render::text::{fit, width};
use crate::ui::theme::{ACCENT, DIM, RED, bold, fg};

/// Draw the hints, and `message` (if not empty) right-aligned in red,
/// never over the hints.
pub fn draw(frame: &mut Frame, area: Rect, hints: &[(&str, &str)], message: &str) {
    let cols = usize::from(area.width);
    let (line, end) = keybar(hints, cols);
    frame.render_widget(line, area);

    if !message.is_empty() {
        let x = cols.saturating_sub(width(message) + 2).max(end);
        let msg = fit(message, cols.saturating_sub(x + 1));
        let msg_area = Rect {
            x: area.x + x as u16,
            width: area.width.saturating_sub(x as u16),
            ..area
        };
        frame.render_widget(Line::styled(msg, bold(RED)), msg_area);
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
}
