//! The top line of every screen: the app name, one tab per screen and a
//! summary at the right.
//!
//!   ◆ upsolvep    1 Problems  2 Notes                 3 notes

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Modifier;
use ratatui::text::{Line, Span};

use super::Screen;
use super::text::width;
use super::theme::{ACCENT, DIM, bold, fg};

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
}
