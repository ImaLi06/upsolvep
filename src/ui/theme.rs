//! Colours, styles and text fitting shared by every screen.

use std::sync::LazyLock;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType};
use unicode_width::UnicodeWidthChar;

/* Theme colours: the same xterm-256 palette indices as the C version. */
pub const ACCENT: Color = Color::Indexed(75);
pub const GREEN: Color = Color::Indexed(114);
pub const RED: Color = Color::Indexed(203);
pub const DIM: Color = Color::Indexed(244);
/// Background of the selected row.
pub const SELECTED_BG: Color = Color::Indexed(236);

pub fn fg(color: Color) -> Style {
    Style::new().fg(color)
}

pub fn bold(color: Color) -> Style {
    Style::new().fg(color).add_modifier(Modifier::BOLD)
}

/// A rounded box with a title on its top border: "╭─ Problems ───╮".
pub fn rounded_box(title: &str, border: Color) -> Block<'_> {
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(fg(border))
        .title(Line::from(vec![
            Span::styled("─", fg(border)),
            Span::styled(format!(" {title} "), bold(ACCENT)),
        ]))
}

/// True if the terminal says it shows 24-bit colour (most modern ones do).
static TRUECOLOR: LazyLock<bool> =
    LazyLock::new(|| std::env::var("COLORTERM").is_ok_and(|v| v == "truecolor" || v == "24bit"));

/// A 0xRRGGBB colour (platform colours): exact on truecolor terminals,
/// otherwise the nearest of the 256 xterm colours.
pub fn rgb(rgb: u32) -> Color {
    let [_, r, g, b] = rgb.to_be_bytes();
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

/// Columns a character takes on screen. Characters the Unicode tables do
/// not know (e.g. icon fonts) count as one.
pub fn char_width(c: char) -> usize {
    c.width().unwrap_or(1)
}

/// Columns a string takes on screen (not bytes, not chars).
pub fn width(s: &str) -> usize {
    s.chars().map(char_width).sum()
}

/// `s` cut into pieces of at most `cols` columns, to show a text whole
/// over several lines. Cuts anywhere, not only at spaces: meant for URLs,
/// which have none. Never splits a character; empty text gives no pieces.
pub fn wrap_columns(s: &str, cols: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    let mut used = 0;
    for c in s.chars() {
        let w = char_width(c);
        // A piece always gets at least one character, even if cols is tiny.
        if used + w > cols && !line.is_empty() {
            lines.push(std::mem::take(&mut line));
            used = 0;
        }
        line.push(c);
        used += w;
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// `s` in exactly `cols` columns: cut with "…" if longer, padded with
/// spaces if shorter. Use it for every column of a table.
pub fn fit(s: &str, cols: usize) -> String {
    if cols == 0 {
        return String::new();
    }
    let total = width(s);
    if total <= cols {
        return format!("{s}{}", " ".repeat(cols - total));
    }
    // Keep what fits in cols - 1 columns, then "…".
    let mut out = String::new();
    let mut used = 0;
    for c in s.chars() {
        if used + char_width(c) > cols - 1 {
            break;
        }
        used += char_width(c);
        out.push(c);
    }
    out.push('…');
    out.push_str(&" ".repeat(cols - 1 - used)); // a wide char may leave a gap
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_pads_and_cuts() {
        assert_eq!(fit("abc", 5), "abc  ");
        assert_eq!(fit("abc", 3), "abc");
        assert_eq!(fit("abcdef", 4), "abc…");
        assert_eq!(fit("abc", 0), "");
        assert_eq!(fit("abc", 1), "…");
    }

    #[test]
    fn wrap_columns_keeps_everything() {
        assert_eq!(wrap_columns("abcdefg", 3), ["abc", "def", "g"]);
        assert_eq!(wrap_columns("abc", 3), ["abc"]);
        assert!(wrap_columns("", 3).is_empty());
        // A wide character that does not fit goes to the next piece.
        assert_eq!(wrap_columns("ab日c", 3), ["ab", "日c"]);
        // Too narrow for anything: still one character per piece, no loop.
        assert_eq!(wrap_columns("日本", 1), ["日", "本"]);
    }

    #[test]
    fn fit_counts_columns_not_bytes() {
        assert_eq!(fit("ñandú", 5), "ñandú"); // 7 bytes, 5 columns
        assert_eq!(width("日本"), 4); // wide characters take two columns
        assert_eq!(fit("日本語", 4), "日… "); // "本" does not fit before "…"
        assert_eq!(width(&fit("日本語", 4)), 4);
    }

    #[test]
    fn xterm256_matches_the_c_version() {
        assert_eq!(xterm256(0x1F, 0x8A, 0xCB), 32); // Codeforces blue
        assert_eq!(xterm256(0xA0, 0xA0, 0xA0), 247); // AtCoder grey -> grey ramp
        assert_eq!(xterm256(0xFF, 0x87, 0x00), 208); // CSES orange
        assert_eq!(xterm256(0, 0, 0), 16);
        assert_eq!(xterm256(0xFF, 0xFF, 0xFF), 231);
    }
}
