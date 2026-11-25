//! The top line of every screen: the app name, one tab per screen and a
//! summary at the right.
//!
//!   ◆ upsolvep    1 Problems  2 Notes                 3 notes

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};

use crate::ui::Screen;
use crate::ui::render::text::width;
use crate::ui::theme::{ACCENT, DIM, bold, fg};

/// Draw the header line in `area`, with the `active` tab highlighted. The
/// summary is left out if it does not fit.
pub fn draw(frame: &mut Frame, area: Rect, active: Screen, summary: &str) {
    let tabs = tabs(active);
    let used = tabs.width() as u16;
    frame.render_widget(tabs, area);

    // The summary in what is left, so it never covers the tabs.
    let rest = Rect {
        x: area.x + used + 1,
        width: area.width.saturating_sub(used + 1),
        ..area
    };
    let summary = format!("{summary}  ");
    if width(&summary) <= usize::from(rest.width) {
        frame.render_widget(Line::styled(summary, fg(DIM)).right_aligned(), rest);
    }
}

/// "  ◆ upsolvep   1 Problems  2 Notes ". Every tab is " <key> <title> ";
/// the active one in reverse video (seen without colours too), the others
/// with the key in the accent colour.
fn tabs(active: Screen) -> Line<'static> {
    let mut spans = vec![Span::styled("  ◆ upsolvep", bold(ACCENT)), Span::raw("   ")];
    for s in Screen::ALL {
        if s == active {
            let style = bold(ACCENT).add_modifier(Modifier::REVERSED);
            spans.push(Span::styled(format!(" {} {} ", s.key(), s.title()), style));
        } else {
            spans.push(Span::raw(" "));
            spans.push(Span::styled(s.key().to_string(), bold(ACCENT)));
            spans.push(Span::styled(format!(" {} ", s.title()), fg(DIM)));
        }
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;

    fn render(cols: u16, active: Screen, summary: &str) -> (String, Vec<bool>) {
        let mut terminal = Terminal::new(TestBackend::new(cols, 1)).unwrap();
        terminal
            .draw(|f| draw(f, f.area(), active, summary))
            .unwrap();
        let buf = terminal.backend().buffer();
        let text = (0..cols).map(|x| buf[(x, 0)].symbol()).collect();
        let reversed = (0..cols)
            .map(|x| buf[(x, 0)].modifier.contains(Modifier::REVERSED))
            .collect();
        (text, reversed)
    }

    #[test]
    fn tabs_with_keys_and_the_active_one_reversed() {
        let (text, reversed) = render(60, Screen::Notes, "3 notes");
        assert_eq!(
            text,
            "  ◆ upsolvep    1 Problems  2 Notes                3 notes  "
        );
        let start = text.chars().position(|c| c == '2').unwrap() - 1;
        let marked: Vec<usize> = (0..60).filter(|&x| reversed[x]).collect();
        assert_eq!(
            marked,
            (start..start + 9).collect::<Vec<_>>(),
            "\" 2 Notes \""
        );
    }

    #[test]
    fn summary_left_out_when_it_does_not_fit() {
        let (text, _) = render(40, Screen::Problems, "Default · all · 3 shown");
        assert_eq!(text.trim_end(), "  ◆ upsolvep    1 Problems  2 Notes");
    }

    /// Columns needed to show `summary`: the tabs, one gap, the summary and
    /// its two trailing spaces.
    fn cols_to_fit(active: Screen, summary: &str) -> u16 {
        (tabs(active).width() + 1 + width(summary) + 2) as u16
    }

    #[test]
    fn problems_tab_is_reversed_when_active() {
        let (text, reversed) = render(60, Screen::Problems, "");
        let start = text.chars().position(|c| c == '1').unwrap() - 1;
        let marked: Vec<usize> = (0..60).filter(|&x| reversed[x]).collect();
        assert_eq!(
            marked,
            (start..start + 12).collect::<Vec<_>>(),
            "\" 1 Problems \""
        );
    }

    #[test]
    fn narrow_terminal_does_not_panic() {
        for active in Screen::ALL {
            for cols in 0..=40 {
                render(cols, active, "3 notes");
            }
        }
    }

    #[test]
    fn summary_shown_when_it_just_fits() {
        let cols = cols_to_fit(Screen::Notes, "3 notes");
        let (text, _) = render(cols, Screen::Notes, "3 notes");
        assert!(text.ends_with("3 notes  "), "{text:?}");

        let (text, _) = render(cols - 1, Screen::Notes, "3 notes");
        assert!(!text.contains("3 notes"), "{text:?}");
    }

    #[test]
    fn summary_width_counts_columns_not_bytes() {
        // 6 columns wide but 8 bytes long: fits only if measured in columns.
        let summary = "問題 3";
        assert_eq!(width(summary), 6);
        let cols = cols_to_fit(Screen::Problems, summary);
        let (text, _) = render(cols, Screen::Problems, summary);
        // A wide character takes two cells; the second one is blank.
        assert!(text.contains('問') && text.contains('題'), "{text:?}");
    }

    #[test]
    fn draws_inside_an_offset_area() {
        let mut terminal = Terminal::new(TestBackend::new(60, 1)).unwrap();
        terminal
            .draw(|f| {
                let area = Rect {
                    x: 5,
                    width: 55,
                    ..f.area()
                };
                draw(f, area, Screen::Notes, "3 notes");
            })
            .unwrap();
        let buf = terminal.backend().buffer();
        let text: String = (0..60).map(|x| buf[(x, 0)].symbol()).collect();
        assert!(text.starts_with("       ◆ upsolvep"), "{text:?}");
        assert!(text.ends_with("3 notes  "), "{text:?}");
    }
}
