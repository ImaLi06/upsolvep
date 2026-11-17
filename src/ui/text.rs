//! Measuring and cutting text by terminal columns (not bytes, not chars).

use unicode_width::UnicodeWidthChar;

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
}
