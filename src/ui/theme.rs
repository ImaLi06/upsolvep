//! Colours, styles, glyphs and shared column widths used by every screen.

use std::sync::LazyLock;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType};

use crate::model::Rgb;
use crate::ui::message::Kind;

// Theme colours: xterm-256 palette indices.
/// Titles, keys, the cursor, icons and focus.
pub const ACCENT: Color = Color::Indexed(75);
/// Solved problems, ticks and the active filter.
pub const GREEN: Color = Color::Indexed(114);
/// Errors, warnings, unsolved problems and destructive actions.
pub const RED: Color = Color::Indexed(203);
/// Secondary text (hints, labels, empty values) and unfocused borders.
pub const DIM: Color = Color::Indexed(244);
/// Code and formulas in notes.
pub const CODE: Color = Color::Indexed(180);
/// Background of the selected row.
pub const SELECTED_BG: Color = Color::Indexed(236);

/// First column of a list row: "▸" on the selected row, a space on the
/// others. The background alone is lost without colours (NO_COLOR).
pub const CURSOR: &str = "▸";

/// Ticked box in a checkbox list.
pub const CHECKED: &str = "[x]";
/// Box with only some of its children ticked (a category in the filter).
pub const PARTIAL: &str = "[-]";
/// Unticked box in a checkbox list.
pub const UNCHECKED: &str = "[ ]";

/// Mark of a solved problem.
pub const SOLVED_MARK: &str = "✓";
/// Mark of an unsolved problem.
pub const UNSOLVED_MARK: &str = "○";
/// Mark of the active saved filter.
pub const ACTIVE_MARK: &str = "●";

/// Horizontal rule: dividers, table rules, box titles.
pub const RULE_H: &str = "─";
/// Vertical rule: column dividers and quote bars.
pub const RULE_V: &str = "│";

/// Columns given to a topic or category icon.
pub const ICON_COLS: usize = 3;
/// Columns of a label before its value ("Topics    DFS, BFS").
pub const LABEL_COLS: usize = 10;

/// The first column of a list row: `CURSOR` if selected, else a space.
pub fn cursor_mark(selected: bool) -> &'static str {
    if selected { CURSOR } else { " " }
}

/// Plain text in `color`.
pub fn fg(color: Color) -> Style {
    Style::new().fg(color)
}

/// Bold text in `color`.
pub fn bold(color: Color) -> Style {
    Style::new().fg(color).add_modifier(Modifier::BOLD)
}

/// How the message line looks: an error bold and red, information in the
/// terminal's own text colour (bold tells them apart without colours).
pub fn message_style(kind: Kind) -> Style {
    match kind {
        Kind::Error => bold(RED),
        Kind::Info => Style::new(),
    }
}

/// A rounded box with a title on its top border: "╭─ Problems ───╮".
pub fn rounded_box(title: &str, border: Color) -> Block<'_> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(fg(border))
        .title(Line::from(vec![
            Span::styled(RULE_H, fg(border)),
            Span::styled(format!(" {title} "), bold(ACCENT)),
        ]))
}

/// True if the terminal says it shows 24-bit colour (most modern ones do).
static TRUECOLOR: LazyLock<bool> =
    LazyLock::new(|| std::env::var("COLORTERM").is_ok_and(|v| v == "truecolor" || v == "24bit"));

/// A colour from the data (platform colours): exact on truecolor terminals,
/// otherwise the nearest of the 256 xterm colours.
pub fn rgb(color: Rgb) -> Color {
    let Rgb { r, g, b } = color;
    if *TRUECOLOR {
        Color::Rgb(r, g, b)
    } else {
        Color::Indexed(xterm256(r, g, b))
    }
}

/// Nearest xterm-256 index: the 6x6x6 colour cube or the grey ramp,
/// whichever is closer.
fn xterm256(r: u8, g: u8, b: u8) -> u8 {
    const LEVEL: [i32; 6] = [0, 95, 135, 175, 215, 255];
    let cube_level = |v: i32| -> usize {
        match v {
            ..48 => 0,
            48..115 => 1,
            _ => ((v - 35) / 40) as usize,
        }
    };
    let dist2 = |(r1, g1, b1): (i32, i32, i32), (r2, g2, b2): (i32, i32, i32)| {
        (r1 - r2).pow(2) + (g1 - g2).pow(2) + (b1 - b2).pow(2)
    };
    let (r, g, b) = (i32::from(r), i32::from(g), i32::from(b));

    let (ri, gi, bi) = (cube_level(r), cube_level(g), cube_level(b));
    let cube = 16 + 36 * ri + 6 * gi + bi;
    let cube_d = dist2((r, g, b), (LEVEL[ri], LEVEL[gi], LEVEL[bi]));

    let avg = (r + g + b) / 3;
    let gray_i = match avg {
        ..8 => 0,
        239.. => 23,
        _ => (avg - 3) / 10,
    };
    let gray_v = 8 + 10 * gray_i;
    let gray_d = dist2((r, g, b), (gray_v, gray_v, gray_v));

    if gray_d < cube_d {
        232 + gray_i as u8
    } else {
        cube as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::render::text::width;

    #[test]
    fn marks_and_rules_are_one_column_wide() {
        // Row layouts count each of these as one column.
        for glyph in [
            CURSOR,
            SOLVED_MARK,
            UNSOLVED_MARK,
            ACTIVE_MARK,
            RULE_H,
            RULE_V,
        ] {
            assert_eq!(width(glyph), 1, "{glyph:?}");
        }
    }

    #[test]
    fn checkboxes_have_the_same_width() {
        // Ticking a box must not shift the rest of the row.
        assert_eq!(width(CHECKED), width(UNCHECKED));
        assert_eq!(width(PARTIAL), width(UNCHECKED));
    }

    #[test]
    fn xterm256_nearest_colors() {
        assert_eq!(xterm256(0x1F, 0x8A, 0xCB), 32); // Codeforces blue
        assert_eq!(xterm256(0xA0, 0xA0, 0xA0), 247); // AtCoder grey -> grey ramp
        assert_eq!(xterm256(0xFF, 0x87, 0x00), 208); // CSES orange
        assert_eq!(xterm256(0, 0, 0), 16);
        assert_eq!(xterm256(0xFF, 0xFF, 0xFF), 231);
    }
}
