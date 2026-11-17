//! The bottom bar of shortcuts: "a add   e edit   q quit".

use ratatui::text::{Line, Span};

use super::text::width;
use super::theme::{ACCENT, DIM, bold, fg};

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
