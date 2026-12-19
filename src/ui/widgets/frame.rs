//! The frame every popup is drawn in: a centred rounded box over the
//! screen, the key hints on its bottom row, and the message shown instead
//! when the screen is too small.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Padding};

use crate::ui::theme::{DIM, RED, bold, fg, rounded_box};

/// Space between a box border and its content: two columns on each side,
/// one row on top, none at the bottom (the key bar sits there).
pub const BOX_PADDING: Padding = Padding::new(2, 2, 1, 0);

/// Blank a `height` x `width` rectangle centred on the screen and draw a
/// rounded border with a title. Returns the area inside it, 2 columns from
/// the sides and 1 row from the top.
pub fn popup_box(frame: &mut Frame, height: u16, width: u16, border: Color, title: &str) -> Rect {
    popup_frame(frame, height, width, border, title, BOX_PADDING)
}

/// Same as `popup_box`, with the given space between border and content.
pub fn popup_frame(
    frame: &mut Frame,
    height: u16,
    width: u16,
    border: Color,
    title: &str,
    padding: Padding,
) -> Rect {
    let screen = frame.area();
    let (w, h) = (width.min(screen.width), height.min(screen.height));
    let area = Rect {
        x: screen.x + (screen.width - w) / 2,
        y: screen.y + (screen.height - h) / 2,
        width: w,
        height: h,
    };
    frame.render_widget(Clear, area); // erase what the background drew there
    let block = rounded_box(title, border).padding(padding);
    let inner = block.inner(area);
    frame.render_widget(block, area);
    inner
}

/// If the screen is smaller than `(min_cols, min_rows)`, blank it and say
/// so. Returns whether it did; then the caller draws nothing else.
pub fn draw_too_small(frame: &mut Frame, (min_cols, min_rows): (u16, u16)) -> bool {
    let screen = frame.area();
    if screen.width >= min_cols && screen.height >= min_rows {
        return false;
    }
    // Cleared: a popup is drawn over a screen that may still fit.
    frame.render_widget(Clear, screen);
    let msg = format!("Terminal too small (min {min_cols}x{min_rows})");
    frame.render_widget(Line::styled(msg, fg(RED)), screen);
    true
}

/// "key label   key label" hints for the bottom row of a popup.
pub fn hints(pairs: &[(&'static str, &'static str, Color)]) -> Line<'static> {
    let mut spans = Vec::new();
    for (i, &(key, label, color)) in pairs.iter().enumerate() {
        if i > 0 {
            spans.push(Span::raw("   "));
        }
        spans.push(Span::styled(key, bold(color)));
        spans.push(Span::raw(" "));
        spans.push(Span::styled(label, fg(DIM)));
    }
    Line::from(spans)
}

/// `hints` cut to `cols` columns: hints before the last are dropped from
/// the end until the rest fits, so the last one (the way out) stays.
pub fn fit_hints(pairs: &[(&'static str, &'static str, Color)], cols: usize) -> Line<'static> {
    let mut kept = pairs.to_vec();
    while kept.len() > 1 && hints(&kept).width() > cols {
        kept.remove(kept.len() - 2);
    }
    hints(&kept)
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    /// The rows of a `cols` x `rows` screen filled with "#", after
    /// `draw_too_small`, and whether it said the screen is too small.
    fn screen(cols: u16, rows: u16) -> (Vec<String>, bool) {
        let mut terminal = Terminal::new(TestBackend::new(cols, rows)).unwrap();
        let mut said = false;
        terminal
            .draw(|f| {
                let filler = "#".repeat(usize::from(cols));
                for y in 0..rows {
                    let row = Rect::new(0, y, cols, 1);
                    f.render_widget(Line::raw(filler.clone()), row);
                }
                said = draw_too_small(f, (40, 8));
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        let lines = (0..rows)
            .map(|y| (0..cols).map(|x| buf[(x, y)].symbol()).collect())
            .collect();
        (lines, said)
    }

    #[test]
    fn too_small_clears_the_screen_and_says_so() {
        let (lines, said) = screen(39, 8);
        assert!(said);
        assert_eq!(lines[0].trim_end(), "Terminal too small (min 40x8)");
        let (lines, said) = screen(60, 7);
        assert!(said);
        assert!(
            lines.iter().all(|l| !l.contains('#')),
            "what was under it is gone"
        );
    }

    #[test]
    fn too_small_draws_nothing_at_the_minimum() {
        let (lines, said) = screen(40, 8);
        assert!(!said);
        assert!(lines.iter().all(|l| *l == "#".repeat(40)));
    }

    #[test]
    fn fit_hints_keeps_the_last_hint() {
        let pairs = [
            ("a", "one", RED),
            ("b", "two", RED),
            ("c", "three", RED),
            ("esc", "close", RED),
        ];
        let text = |cols| fit_hints(&pairs, cols).to_string();
        assert_eq!(text(100), "a one   b two   c three   esc close");
        assert_eq!(text(30), "a one   b two   esc close");
        assert_eq!(
            text(10),
            "esc close",
            "the last one even if it does not fit"
        );
    }

    #[test]
    fn popup_fits_a_small_screen() {
        let mut terminal = Terminal::new(TestBackend::new(30, 5)).unwrap();
        terminal
            .draw(|f| {
                let inner = popup_box(f, 7, 52, RED, "t");
                assert!(inner.width <= 30 && inner.height <= 5);
            })
            .unwrap();
    }
}
