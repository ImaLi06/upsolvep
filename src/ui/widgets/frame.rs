//! The frame every popup is drawn in: a centred rounded box over the
//! screen, and the key hints on its bottom row.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Padding};

use crate::ui::theme::{DIM, bold, fg, rounded_box};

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

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::ui::theme::RED;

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
