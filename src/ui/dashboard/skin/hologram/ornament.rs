//! The small shapes: a line with a knob where a share ends, and a bright
//! upright before a key.

use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};

use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::skin::shapes::{HELD, full_cells, key_and_air, titled};
use crate::ui::dashboard::skin::{Heading, Ornament};
use crate::ui::dashboard::tones::Role;

/// Before a key, and before what is selected where there is no colour.
pub(super) const BAR: &str = "┃";
const FULL: &str = "━";
const LEFT: &str = "─";
const KNOB: &str = "●";
/// A node of the network that is on: it starts here, or is at work.
pub(super) const ON: &str = "◉";
pub(super) const OFF: &str = "○";
/// Before a heading, and after it where there is room.
const BEFORE: &str = "━━ ";
const AFTER: &str = " ───";

pub(super) struct Lines;

impl Ornament for Lines {
    fn heading(&self, of: Heading, width: u16, paint: &Paint) -> Vec<Line<'static>> {
        let words = titled(of).fg(paint.role(Role::Bright)).bold();
        let mut line = Line::from(vec![BEFORE.fg(paint.accent()), words]);
        let after = AFTER.fg(paint.role(Role::Track));
        if line.width() + after.width() <= width.into() {
            line.push_span(after);
        }
        vec![line, Line::raw("")]
    }

    fn cap(&self, key: &str, what: &str, paint: &Paint) -> Vec<Span<'static>> {
        let (named, air) = key_and_air(key);
        let mut cap = Vec::from(key_on_bar(format!(" {named} "), paint));
        cap.push(format!("{air}{what}").fg(paint.role(Role::Text)));
        cap
    }

    /// The knob stands where the full part ends, so one cell is its own.
    fn gauge(&self, share: u8, width: usize, colour: Color, paint: &Paint) -> Line<'static> {
        let Some(line) = width.checked_sub(1) else {
            return Line::default();
        };
        let full = full_cells(share, line);
        Line::from(vec![
            FULL.repeat(full).fg(colour),
            KNOB.fg(colour),
            LEFT.repeat(line - full).fg(paint.role(Role::Track)),
        ])
    }

    fn bar(&self) -> &'static str {
        BAR
    }

    fn pointer(&self) -> &'static str {
        ON
    }

    fn hint(&self, key: &str, what: &str, paint: &Paint) -> Vec<Span<'static>> {
        let key = format!(" {key} ").replace(' ', HELD);
        let mut cap = Vec::from(key_on_bar(key, paint));
        cap.push(format!("{HELD}{what}").fg(paint.role(Role::Text)));
        cap
    }
}

fn key_on_bar(key: String, paint: &Paint) -> [Span<'static>; 2] {
    let on_cap = Style::new()
        .fg(paint.role(Role::OnCap))
        .bg(paint.role(Role::Cap));
    [BAR.fg(paint.accent()), Span::styled(key, on_cap.bold())]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_knob_stands_where_the_share_ends() {
        let said = |share, width| {
            let gauge = Lines.gauge(share, width, Color::Reset, &Paint::PLAIN);
            gauge.to_string()
        };
        assert_eq!(said(0, 6), "●─────");
        assert_eq!(said(1, 6), "━●────", "used, if only a little");
        assert_eq!(said(60, 6), "━━━●──");
        assert_eq!(said(99, 6), "━━━━●─", "not all of it");
        assert_eq!(said(100, 6), "━━━━━●");
        assert_eq!((said(50, 1), said(50, 0)), ("●".into(), String::new()));
    }

    #[test]
    fn keys_set_one_under_another_begin_their_words_together() {
        let said = |key| Line::from(Lines.cap(key, "open", &Paint::PLAIN)).to_string();
        assert_eq!(said("enter"), "┃ enter  open");
        assert_eq!(said("u    "), "┃ u      open");
    }

    #[test]
    fn a_key_in_a_dialog_is_not_torn_at_a_blank() {
        let hint = Lines.hint("any other key", "cancels", &Paint::PLAIN);
        assert!(hint.iter().all(|span| !span.content.contains(' ')));
        assert_eq!(hint[0].content, BAR);
    }

    #[test]
    fn a_heading_has_its_line_after_it_only_where_that_fits() {
        let said = |of, width| Lines.heading(of, width, &Paint::PLAIN)[0].to_string();
        assert_eq!(said(Heading::Title("limits"), 13), "━━ Limits ───");
        assert_eq!(said(Heading::Title("limits"), 12), "━━ Limits");
        assert_eq!(said(Heading::Name("work"), 0), "━━ work");
    }
}
