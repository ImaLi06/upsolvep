//! Markdown to terminal lines: headings, emphasis, code, lists, quotes,
//! links, tables and rules. Formulas (`$...$` in the text, `$$...$$` on
//! lines of their own) are converted to Unicode (see `latex`) and shown in
//! their own colour.
//!
//! The text is wrapped here, not by ratatui, so that the wrapped lines of a
//! list item or a quote keep its indentation.
//!
//! A `$$...$$` formula can also be drawn as an image (see `formula`): the
//! rows it needs hold its Unicode text, and `Rendered::draw` puts the image
//! over them when the formula is wholly on screen. Cut by an edge, the
//! Unicode text shows instead of half an image.
//!
//! Unlike standard Markdown, a single newline breaks the line (as in
//! Obsidian or GitHub comments): a note shows the lines as they were
//! written. A blank line still separates paragraphs.

use pulldown_cmark::{Event, Options, Parser, Tag, TagEnd};
use ratatui::Frame;
use ratatui::layout::{Rect, Size};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Paragraph};

use crate::ui::render::text::{fit, width, wrap_columns, wrap_spans};
use crate::ui::render::{formula, latex};
use crate::ui::theme::{ACCENT, CODE, DIM, RULE_H, RULE_V, bold, fg};

/// Narrowest layout: below this, lines are laid out this wide anyway (and
/// clipped by the screen).
const MIN_WIDTH: usize = 10;

/// `text` as lines of at most `width` columns.
pub fn render(text: &str, width: usize) -> Rendered {
    let options = Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TABLES
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_MATH;
    let mut r = Renderer::new(width.max(MIN_WIDTH));
    for event in Parser::new_ext(text, options) {
        r.event(event);
    }
    r.flush();
    Rendered {
        lines: r.out,
        images: r.images,
    }
}

/// Rendered Markdown: its lines (one row each) and the formulas to draw as
/// images over some of them.
#[derive(Default)]
pub struct Rendered {
    /// One per row.
    pub lines: Vec<Line<'static>>,
    /// Formulas to draw over `lines`.
    pub images: Vec<ImageSpot>,
}

/// A `$$...$$` formula to draw as an image.
pub struct ImageSpot {
    /// Its first row in `Rendered::lines`.
    pub row: usize,
    /// Columns before it (prefixes and indentation).
    pub col: u16,
    /// The block of rows and columns it takes: its Unicode text, cleared
    /// before the image goes over it.
    pub block: Size,
    /// The formula's source, without the `$$`.
    pub latex: String,
}

impl Rendered {
    /// `header` lines, then these.
    pub fn below(header: Vec<Line<'static>>, body: Rendered) -> Rendered {
        let shift = header.len();
        let mut lines = header;
        lines.extend(body.lines);
        let images = body
            .images
            .into_iter()
            .map(|spot| ImageSpot {
                row: spot.row + shift,
                ..spot
            })
            .collect();
        Rendered { lines, images }
    }

    /// Draw the rows from `scroll` on in `area`. A formula wholly in view
    /// is drawn as its image; one cut by an edge keeps its Unicode text.
    pub fn draw(self, frame: &mut Frame, area: Rect, scroll: usize) {
        let rows = usize::from(area.height);
        frame.render_widget(
            Paragraph::new(self.lines).scroll((u16::try_from(scroll).unwrap_or(u16::MAX), 0)),
            area,
        );
        for spot in self.images {
            let height = usize::from(spot.block.height);
            if spot.row < scroll || spot.row + height > scroll + rows {
                continue; // not wholly in view
            }
            let x = area.x + spot.col;
            let y = area.y + (spot.row - scroll) as u16;
            let block = Rect::new(x, y, spot.block.width, spot.block.height).intersection(area);
            frame.render_widget(Clear, block);
            formula::draw(frame, x, y, &spot.latex);
        }
    }
}

/// What the current block is inside of: it decides the line prefixes.
enum Container {
    /// "│ " on every line.
    Quote,
    /// "• " or "3. " on the item's first line, spaces as wide on the rest.
    Item { marker: String, used: bool },
}

#[derive(Default)]
struct Table {
    rows: Vec<Vec<String>>,
    row: Vec<String>,
    cell: String,
}

struct Renderer {
    width: usize,
    out: Vec<Line<'static>>,
    /// The paragraph (or heading, item text...) being collected.
    inline: Vec<Span<'static>>,
    /// Styles of the open emphasis, strong, link... applied together.
    styles: Vec<Style>,
    containers: Vec<Container>,
    /// Open lists: the next number of an ordered one, `None` for bullets.
    lists: Vec<Option<u64>>,
    /// A block ended: the next one starts after a blank line.
    need_blank: bool,
    /// Inside a code block: its text so far.
    code: Option<String>,
    /// Open links: the URL and where their text starts in `inline`.
    links: Vec<(String, usize)>,
    table: Option<Table>,
    /// Formulas to draw as images.
    images: Vec<ImageSpot>,
}

impl Renderer {
    fn new(width: usize) -> Self {
        Renderer {
            width,
            out: Vec::new(),
            inline: Vec::new(),
            styles: Vec::new(),
            containers: Vec::new(),
            lists: Vec::new(),
            need_blank: false,
            code: None,
            links: Vec::new(),
            table: None,
            images: Vec::new(),
        }
    }

    fn style(&self) -> Style {
        self.styles
            .iter()
            .fold(Style::new(), |acc, s| acc.patch(*s))
    }

    fn event(&mut self, event: Event) {
        match event {
            Event::Start(tag) => self.start(tag),
            Event::End(tag) => self.end(tag),
            Event::Text(t) => self.text(&t, self.style()),
            Event::Code(t) => self.text(&t, self.style().patch(fg(CODE))),
            Event::InlineMath(t) => {
                // Inside the text; a `\\` line break becomes a space.
                let formula = latex::to_unicode(&t).replace('\n', " ");
                self.text(&formula, math());
            }
            Event::DisplayMath(t) => self.display_math(&t),
            Event::InlineHtml(t) => self.text(&t, fg(DIM)),
            Event::Html(t) => {
                for line in t.lines() {
                    self.text(line, fg(DIM));
                    self.flush();
                }
            }
            // A newline inside a paragraph: kept (see the module docs).
            Event::SoftBreak | Event::HardBreak => self.flush(),
            Event::Rule => {
                self.flush();
                self.start_block();
                let (first, _) = self.prefixes();
                let cols = self.width.saturating_sub(spans_width(&first));
                let mut line = first;
                line.push(Span::styled(RULE_H.repeat(cols), fg(DIM)));
                self.out.push(Line::from(line));
                self.need_blank = true;
            }
            Event::TaskListMarker(done) => {
                self.text(if done { "☑ " } else { "☐ " }, fg(ACCENT));
            }
            Event::FootnoteReference(name) => self.text(&format!("[^{name}]"), fg(DIM)),
        }
    }

    fn start(&mut self, tag: Tag) {
        match tag {
            Tag::Paragraph => self.start_block(),
            Tag::Heading { level, .. } => {
                self.flush();
                self.start_block();
                // The "#" stay, dimmed: the level shows without colours.
                let marks = "#".repeat(level as usize);
                self.inline.push(Span::styled(format!("{marks} "), fg(DIM)));
                self.styles.push(bold(ACCENT));
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.start_block();
                self.containers.push(Container::Quote);
            }
            Tag::CodeBlock(_) => {
                self.flush();
                self.start_block();
                self.code = Some(String::new());
            }
            Tag::HtmlBlock => {
                self.flush();
                self.start_block();
            }
            Tag::List(start) => {
                self.flush(); // the text of the item this list is inside
                if self.lists.is_empty() {
                    self.start_block();
                }
                self.lists.push(start);
            }
            Tag::Item => {
                self.flush();
                self.start_block(); // a blank line only in loose lists
                let marker = match self.lists.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        format!("{}. ", *n - 1)
                    }
                    _ => "• ".to_string(),
                };
                self.containers.push(Container::Item {
                    marker,
                    used: false,
                });
            }
            Tag::Emphasis => self
                .styles
                .push(Style::new().add_modifier(Modifier::ITALIC)),
            Tag::Strong => self.styles.push(Style::new().add_modifier(Modifier::BOLD)),
            Tag::Strikethrough => self
                .styles
                .push(Style::new().add_modifier(Modifier::CROSSED_OUT)),
            Tag::Link { dest_url, .. } => {
                self.links.push((dest_url.to_string(), self.inline.len()));
                self.styles
                    .push(fg(ACCENT).add_modifier(Modifier::UNDERLINED));
            }
            Tag::Image { .. } => self.text("[image: ", fg(DIM)),
            Tag::Table(_) => {
                self.flush();
                self.start_block();
                self.table = Some(Table::default());
            }
            _ => {} // table head / rows / cells, footnotes, ...
        }
    }

    fn end(&mut self, tag: TagEnd) {
        match tag {
            TagEnd::Paragraph | TagEnd::HtmlBlock => {
                self.flush();
                self.need_blank = true;
            }
            TagEnd::Heading(_) => {
                self.styles.pop();
                self.flush();
                self.need_blank = true;
            }
            TagEnd::BlockQuote(_) => {
                self.flush();
                self.containers.pop();
                self.need_blank = true;
            }
            TagEnd::CodeBlock => {
                let code = self.code.take().unwrap_or_default();
                self.code_lines(&code);
                self.need_blank = true;
            }
            TagEnd::List(_) => {
                self.flush();
                self.lists.pop();
                if self.lists.is_empty() {
                    self.need_blank = true;
                }
            }
            TagEnd::Item => {
                self.flush();
                self.containers.pop();
            }
            TagEnd::Emphasis | TagEnd::Strong | TagEnd::Strikethrough => {
                self.styles.pop();
            }
            TagEnd::Link => {
                self.styles.pop();
                if let Some((url, start)) = self.links.pop() {
                    let text: String = self.inline[start.min(self.inline.len())..]
                        .iter()
                        .map(|s| s.content.as_ref())
                        .collect();
                    // "[text](url)" shows the URL; "<url>" only once.
                    if !url.is_empty() && text != url {
                        self.text(&format!(" ({url})"), fg(DIM));
                    }
                }
            }
            TagEnd::Image => self.text("]", fg(DIM)),
            TagEnd::TableCell => {
                if let Some(t) = &mut self.table {
                    let cell = std::mem::take(&mut t.cell);
                    t.row.push(cell.trim().to_string());
                }
            }
            TagEnd::TableHead | TagEnd::TableRow => {
                if let Some(t) = &mut self.table {
                    let row = std::mem::take(&mut t.row);
                    t.rows.push(row);
                }
            }
            TagEnd::Table => {
                if let Some(t) = self.table.take() {
                    self.table_lines(t);
                }
                self.need_blank = true;
            }
            _ => {}
        }
    }

    /// Text in the current style, wherever it goes: a code block, a table
    /// cell or the paragraph.
    fn text(&mut self, t: &str, style: Style) {
        if let Some(code) = &mut self.code {
            code.push_str(t);
        } else if let Some(table) = &mut self.table {
            table.cell.push_str(t);
        } else {
            self.inline.push(Span::styled(t.to_string(), style));
        }
    }

    /// A blank line before a block, if the previous one asked for it.
    fn start_block(&mut self) {
        if self.need_blank && !self.out.is_empty() {
            // Quotes keep their bar on the blank line.
            let bars: Vec<Span<'static>> = self
                .containers
                .iter()
                .filter(|c| matches!(c, Container::Quote))
                .map(|_| Span::styled(RULE_V, fg(DIM)))
                .collect();
            self.out.push(Line::from(bars));
        }
        self.need_blank = false;
    }

    /// The prefixes of the next line and of the lines after it. Marks the
    /// open items as used: their marker shows only once.
    fn prefixes(&mut self) -> (Vec<Span<'static>>, Vec<Span<'static>>) {
        let first = self.prefix();
        for c in &mut self.containers {
            if let Container::Item { used, .. } = c {
                *used = true;
            }
        }
        (first, self.prefix())
    }

    fn prefix(&self) -> Vec<Span<'static>> {
        self.containers
            .iter()
            .map(|c| match c {
                Container::Quote => Span::styled(format!("{RULE_V} "), fg(DIM)),
                Container::Item {
                    marker,
                    used: false,
                } => Span::styled(marker.clone(), fg(ACCENT)),
                Container::Item { marker, used: true } => Span::raw(" ".repeat(width(marker))),
            })
            .collect()
    }

    /// Lay the collected paragraph out into `out`.
    fn flush(&mut self) {
        if self.inline.is_empty() {
            return;
        }
        let spans = std::mem::take(&mut self.inline);
        let (first, rest) = self.prefixes();
        self.out
            .extend(wrap_spans(&spans, self.width, &first, &rest));
    }

    /// A `$$...$$` formula: on lines of its own, indented; `\\` starts a
    /// new line.
    fn display_math(&mut self, src: &str) {
        self.flush(); // the text before it
        let indent = Span::raw("    ");
        let (mut first, mut rest) = self.prefixes();
        first.push(indent.clone());
        rest.push(indent);
        let start = self.out.len();
        let col = spans_width(&first);

        let lines = latex::display_lines(src);
        if let [line] = lines.as_slice() {
            // One line: wrapped like text if it is too long.
            let spans = [Span::styled(line.clone(), math())];
            self.out
                .extend(wrap_spans(&spans, self.width, &first, &rest));
        } else {
            // A layout (aligned rows, a matrix): kept as it is, never
            // wrapped (that would break the alignment); a line too long is
            // clipped.
            let mut prefix = first;
            for line in lines {
                let mut spans = std::mem::replace(&mut prefix, rest.clone());
                spans.push(Span::styled(line, math()));
                self.out.push(Line::from(spans));
            }
        }

        // As an image, if there is one and it fits: its rows hold the
        // Unicode text (shown when the image cannot be), with blank rows
        // added if the image is taller.
        let latex = src.trim();
        let Some(image) = formula::size(latex) else {
            return;
        };
        if col + usize::from(image.width) > self.width {
            return; // too wide: the Unicode text, wrapped, stays
        }
        let text_rows = self.out.len() - start;
        while self.out.len() - start < usize::from(image.height) {
            self.out.push(Line::from(rest.clone()));
        }
        let text_width = self.out[start..start + text_rows]
            .iter()
            .map(|l| l.width().saturating_sub(col))
            .max()
            .unwrap_or(0);
        let rows = self.out.len() - start;
        self.images.push(ImageSpot {
            row: start,
            col: col as u16,
            block: Size::new(
                image.width.max(text_width as u16),
                u16::try_from(rows).unwrap_or(u16::MAX),
            ),
            latex: latex.to_string(),
        });
    }

    /// A code block: indented, in the code colour, cut (not wrapped at
    /// words) when a line is too long.
    fn code_lines(&mut self, code: &str) {
        let (first, rest) = self.prefixes();
        let cols = self.width.saturating_sub(spans_width(&first) + 2).max(1);
        let mut prefix = first;
        for line in code.trim_end_matches('\n').split('\n') {
            let line = line.replace('\t', "    ");
            let mut pieces = wrap_columns(&line, cols);
            if pieces.is_empty() {
                pieces.push(String::new()); // keep blank lines of code
            }
            for piece in pieces {
                let mut spans = std::mem::replace(&mut prefix, rest.clone());
                spans.push(Span::raw("  "));
                spans.push(Span::styled(piece, fg(CODE)));
                self.out.push(Line::from(spans));
            }
        }
    }

    /// A table: columns as wide as their widest cell (narrowed to fit), the
    /// header in bold and a rule under it.
    fn table_lines(&mut self, table: Table) {
        let cols = table.rows.iter().map(Vec::len).max().unwrap_or(0);
        if cols == 0 {
            return;
        }
        let mut widths = vec![1; cols];
        for row in &table.rows {
            for (c, cell) in row.iter().enumerate() {
                widths[c] = widths[c].max(width(cell));
            }
        }
        let (first, rest) = self.prefixes();
        let room = self
            .width
            .saturating_sub(spans_width(&first) + 3 * (cols - 1));
        // Too wide: narrow the widest column, one column at a time.
        while widths.iter().sum::<usize>() > room {
            let Some(widest) = (0..cols).max_by_key(|&c| widths[c]) else {
                break;
            };
            if widths[widest] <= 1 {
                break;
            }
            widths[widest] -= 1;
        }

        let sep = || Span::styled(format!(" {RULE_V} "), fg(DIM));
        let mut prefix = first;
        for (r, row) in table.rows.iter().enumerate() {
            let mut spans = std::mem::replace(&mut prefix, rest.clone());
            for (c, w) in widths.iter().enumerate() {
                if c > 0 {
                    spans.push(sep());
                }
                let cell = fit(row.get(c).map_or("", String::as_str), *w);
                let style = if r == 0 {
                    Style::new().add_modifier(Modifier::BOLD)
                } else {
                    Style::new()
                };
                spans.push(Span::styled(cell, style));
            }
            self.out.push(Line::from(spans));
            if r == 0 {
                let rule: Vec<String> = widths.iter().map(|w| RULE_H.repeat(*w)).collect();
                let mut spans = rest.clone();
                spans.push(Span::styled(
                    rule.join(&format!("{RULE_H}┼{RULE_H}")),
                    fg(DIM),
                ));
                self.out.push(Line::from(spans));
            }
        }
    }
}

fn math() -> Style {
    fg(CODE).add_modifier(Modifier::ITALIC)
}

fn spans_width(spans: &[Span]) -> usize {
    spans.iter().map(|s| width(&s.content)).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
            .collect()
    }

    fn show(md: &str, width: usize) -> Vec<String> {
        let lines = texts(&render(md, width).lines);
        for l in &lines {
            println!("|{l}|");
        }
        lines
    }

    /// The style of the first span containing `text`.
    fn style_of(lines: &[Line], text: &str) -> Style {
        lines
            .iter()
            .flat_map(|l| l.spans.iter())
            .find(|s| s.content.contains(text))
            .unwrap_or_else(|| panic!("{text} not found"))
            .style
    }

    #[test]
    fn headings_and_paragraphs() {
        let md = "# Segment tree\n\nA tree over\nan array.\n\n## Lazy";
        assert_eq!(
            show(md, 40),
            [
                "# Segment tree",
                "",
                "A tree over",
                "an array.",
                "",
                "## Lazy"
            ],
            "a single newline is kept"
        );
        let lines = render(md, 40).lines;
        assert_eq!(style_of(&lines, "Segment"), bold(ACCENT));
        assert_eq!(style_of(&lines, "#"), fg(DIM));
    }

    #[test]
    fn paragraphs_wrap_at_words() {
        assert_eq!(
            show("one two three four five", 10),
            ["one two", "three four", "five"]
        );
    }

    #[test]
    fn inline_styles() {
        let lines = render("*it* **bold** ~~no~~ `code` $x^2$", 40).lines;
        assert_eq!(texts(&lines), ["it bold no code x²"]);
        assert!(
            style_of(&lines, "it")
                .add_modifier
                .contains(Modifier::ITALIC)
        );
        assert!(
            style_of(&lines, "bold")
                .add_modifier
                .contains(Modifier::BOLD)
        );
        assert!(
            style_of(&lines, "no")
                .add_modifier
                .contains(Modifier::CROSSED_OUT)
        );
        assert_eq!(style_of(&lines, "code").fg, Some(CODE));
        assert_eq!(style_of(&lines, "x²"), math());
    }

    #[test]
    fn lists_keep_their_indentation() {
        let md = "- first item is long\n- second\n  - nested one\n\n3. three\n4. four";
        assert_eq!(
            show(md, 14),
            [
                "• first item",
                "  is long",
                "• second",
                "  • nested one",
                "",
                "3. three",
                "4. four",
            ]
        );
    }

    #[test]
    fn loose_lists_have_blank_lines() {
        let md = "- one\n\n- two\n\nAfter.";
        assert_eq!(show(md, 20), ["• one", "", "• two", "", "After."]);
    }

    #[test]
    fn task_lists() {
        assert_eq!(show("- [ ] todo\n- [x] done", 20), ["• ☐ todo", "• ☑ done"]);
    }

    #[test]
    fn quotes_mark_every_line() {
        let md = "> quoted text that wraps\n>\n> again";
        assert_eq!(
            show(md, 12),
            ["│ quoted", "│ text that", "│ wraps", "│", "│ again"]
        );
    }

    #[test]
    fn code_blocks_are_indented_and_cut() {
        let md = "```cpp\nint main() {\n\n  return 0;\n}\n```";
        assert_eq!(
            show(md, 12),
            ["  int main()", "   {", "  ", "    return 0", "  ;", "  }"]
        );
        assert_eq!(style_of(&render(md, 12).lines, "int").fg, Some(CODE));
    }

    #[test]
    fn links_show_their_url_once() {
        assert_eq!(
            show("[CSES](https://cses.fi) and <https://a.b>", 60),
            ["CSES (https://cses.fi) and https://a.b"]
        );
    }

    #[test]
    fn tables_line_up() {
        let md = "| n | name |\n|---|---|\n| 1 | Two Sum |\n| 10 | Zeta |";
        assert_eq!(
            show(md, 40),
            [
                "n  │ name   ",
                "───┼────────",
                "1  │ Two Sum",
                "10 │ Zeta   "
            ]
        );
        // Too wide: the widest column is narrowed.
        assert_eq!(show(md, 10)[2], "1  │ Two …");
    }

    #[test]
    fn formulas() {
        let md = "Sum $\\sum_{i=1}^n a_i$ fits.\n\n$$\n\\begin{aligned} s &= a + b \\\\ &\\le c \\end{aligned}\n$$\n\n- item $x_i$";
        assert_eq!(
            show(md, 40),
            [
                "Sum ∑ᵢ₌₁ⁿ aᵢ fits.",
                "",
                "    s = a + b",
                "      ≤ c",
                "",
                "• item xᵢ"
            ]
        );
        // The spaces a command adds around a word (" mod ") survive.
        assert_eq!(show(r"$\gcd(b, a \bmod b)$", 40), ["gcd(b, a mod b)"]);
    }

    #[test]
    fn rules_and_empty_text() {
        let rule = "─".repeat(10);
        assert_eq!(show("a\n\n---\n\nb", 10), ["a", "", &rule, "", "b"]);
        // Narrower than MIN_WIDTH: laid out at MIN_WIDTH.
        assert_eq!(show("---", 3), [rule.as_str()]);
        assert!(render("", 20).lines.is_empty());
    }

    /// Text of a fake `cols` x `rows` screen after drawing `r` from `scroll`.
    fn screen(r: Rendered, cols: u16, rows: u16, scroll: usize) -> Vec<String> {
        use ratatui::Terminal;
        use ratatui::backend::TestBackend;
        let mut terminal = Terminal::new(TestBackend::new(cols, rows)).unwrap();
        terminal.draw(|f| r.draw(f, f.area(), scroll)).unwrap();
        let buf = terminal.backend().buffer();
        (0..rows)
            .map(|y| (0..cols).map(|x| buf[(x, y)].symbol()).collect())
            .collect()
    }

    #[test]
    fn no_images_unless_the_terminal_shows_them() {
        let r = render("$$\\frac{a}{b}$$", 40);
        assert!(r.images.is_empty());
        assert_eq!(texts(&r.lines), ["    a/b"]);
    }

    #[test]
    fn display_formulas_as_images() {
        formula::enable_for_test();
        let md = "Before\n\n$$\\frac{n(n+1)}{2}$$\n\nAfter $x^2$";
        let r = render(md, 40);
        let image = formula::size(r"\frac{n(n+1)}{2}").unwrap();
        assert_eq!(r.images.len(), 1, "only the display formula");
        let spot = &r.images[0];
        assert_eq!((spot.row, spot.col), (2, 4));
        assert_eq!(spot.block.height, image.height, "rows reserved for it");
        // The reserved rows start with the Unicode text.
        assert_eq!(texts(&r.lines)[2], "    (n(n + 1))/2");
        assert!(texts(&r.lines).contains(&"After x²".to_string()));

        // Wholly in view: the image (half blocks here) instead of the text.
        let shown = screen(render(md, 40), 40, 12, 0);
        assert!(!shown.iter().any(|l| l.contains("(n(n + 1))/2")));
        assert!(shown.iter().any(|l| l.contains('▀') || l.contains('▄')));

        // Cut by the top edge: the Unicode text, no image.
        let shown = screen(render(md, 40), 40, 12, 3);
        assert!(!shown.iter().any(|l| l.contains('▀') || l.contains('▄')));
    }

    #[test]
    fn images_too_wide_stay_text() {
        formula::enable_for_test();
        let wide = format!("$${}$$", "x + ".repeat(30) + "x");
        assert!(render(&wide, 40).images.is_empty());
    }

    #[test]
    fn header_lines_move_the_images_down() {
        formula::enable_for_test();
        let body = render("$$x^2$$", 40);
        let r = Rendered::below(vec![Line::raw("title"), Line::raw("")], body);
        assert_eq!(r.images[0].row, 2);
        assert_eq!(texts(&r.lines)[0], "title");
    }
}
