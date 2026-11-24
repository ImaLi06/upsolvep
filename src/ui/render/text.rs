//! Measuring and cutting text by terminal columns (not bytes, not chars).

use ratatui::text::{Line, Span};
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

/// A word for `wrap_spans`: characters between spaces, possibly in several
/// styles ("**bold**," is one word in two spans).
#[derive(Default)]
struct Word {
    spans: Vec<Span<'static>>,
    width: usize,
    /// Spaces came before it (it is not glued to the previous word).
    space_before: bool,
}

/// Lay styled text out in lines of at most `width` columns, breaking at
/// spaces. The first line starts with `first`, the others with `rest` (the
/// indentation of a list item or a quote). Runs of spaces become one; a word
/// wider than a line is cut. Empty text gives no lines.
pub fn wrap_spans(
    spans: &[Span<'static>],
    width: usize,
    first: &[Span<'static>],
    rest: &[Span<'static>],
) -> Vec<Line<'static>> {
    // Split into words.
    let mut words: Vec<Word> = Vec::new();
    let mut word = Word::default();
    let mut space = false;
    for span in spans {
        let mut piece = String::new();
        for c in span.content.chars() {
            if c.is_whitespace() {
                if !piece.is_empty() {
                    word.spans
                        .push(Span::styled(std::mem::take(&mut piece), span.style));
                }
                if !word.spans.is_empty() {
                    words.push(std::mem::take(&mut word));
                }
                space = true;
                continue;
            }
            if word.spans.is_empty() && piece.is_empty() {
                word.space_before = space;
                space = false;
            }
            piece.push(c);
            word.width += char_width(c);
        }
        if !piece.is_empty() {
            word.spans.push(Span::styled(piece, span.style));
        }
    }
    if !word.spans.is_empty() {
        words.push(word);
    }

    // Fill the lines.
    let prefix_width = |p: &[Span]| p.iter().map(|s| width_of(s)).sum::<usize>();
    let mut lines = Vec::new();
    let mut line: Vec<Span<'static>> = first.to_vec();
    let mut used = prefix_width(first);
    let mut empty = true; // no word on this line yet
    for w in words {
        let gap = usize::from(!empty && w.space_before);
        if !empty && used + gap + w.width > width {
            lines.push(Line::from(std::mem::replace(&mut line, rest.to_vec())));
            used = prefix_width(rest);
            empty = true;
        } else if gap == 1 {
            line.push(Span::raw(" "));
            used += 1;
        }
        if used + w.width <= width {
            line.extend(w.spans);
            used += w.width;
        } else {
            // Wider than the line: cut it, one character at a time.
            for span in w.spans {
                for c in span.content.chars() {
                    let cw = char_width(c);
                    if used + cw > width && !empty {
                        lines.push(Line::from(std::mem::replace(&mut line, rest.to_vec())));
                        used = prefix_width(rest);
                    }
                    line.push(Span::styled(c.to_string(), span.style));
                    used += cw;
                    empty = false;
                }
            }
        }
        empty = false;
    }
    if !empty {
        lines.push(Line::from(line));
    }
    lines
}

fn width_of(span: &Span) -> usize {
    width(&span.content)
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
    use ratatui::style::{Modifier, Style};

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

    /// The text of each line.
    fn texts(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect()
    }

    #[test]
    fn wrap_spans_breaks_at_spaces_with_prefixes() {
        let text = [Span::raw("one two  three four")];
        let lines = wrap_spans(&text, 9, &[Span::raw("- ")], &[Span::raw("  ")]);
        assert_eq!(texts(&lines), ["- one two", "  three", "  four"]);
        assert!(wrap_spans(&[Span::raw("  ")], 9, &[], &[]).is_empty());
    }

    #[test]
    fn wrap_spans_keeps_glued_spans_together() {
        // "bold," is one word in two styles: never split at the comma.
        let bold = Style::new().add_modifier(Modifier::BOLD);
        let text = [
            Span::raw("aaaa "),
            Span::styled("bold", bold),
            Span::raw(", end"),
        ];
        let lines = wrap_spans(&text, 8, &[], &[]);
        assert_eq!(texts(&lines), ["aaaa", "bold,", "end"]);
        assert_eq!(lines[1].spans[0].style, bold);
    }

    #[test]
    fn wrap_spans_cuts_long_words() {
        let lines = wrap_spans(&[Span::raw("ab abcdefgh")], 4, &[], &[Span::raw(" ")]);
        assert_eq!(texts(&lines), ["ab", " abc", " def", " gh"]);
    }

    #[test]
    fn fit_counts_columns_not_bytes() {
        assert_eq!(fit("ñandú", 5), "ñandú"); // 7 bytes, 5 columns
        assert_eq!(width("日本"), 4); // wide characters take two columns
        assert_eq!(fit("日本語", 4), "日… "); // "本" does not fit before "…"
        assert_eq!(width(&fit("日本語", 4)), 4);
    }
}
