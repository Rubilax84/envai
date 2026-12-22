//! A part's heading on the main screen: its name in capitals and a rule to the
//! right edge. The parts must read apart without colour, and a lowercase muted
//! name looked like one more line of the part above it.

use ratatui::style::Stylize;
use ratatui::text::{Line, Span};

use super::paint::Paint;
use super::tones::Role;

const RULE: char = '─';
/// The heading and the empty line under it, so a part's first line stands
/// apart from its name.
pub(super) const HEIGHT: u16 = 2;

/// The heading and the empty line under it.
pub(super) fn lines(name: &str, width: u16, paint: &Paint) -> [Line<'static>; 2] {
    [heading(name, width, paint), Line::raw("")]
}

/// `name` in capitals, then a rule filling the rest of `width`.
pub(super) fn heading(name: &str, width: u16, paint: &Paint) -> Line<'static> {
    let name = name.to_uppercase();
    let rest = usize::from(width).saturating_sub(name.chars().count() + 1);
    let mut spans = vec![Span::raw(name).fg(paint.role(Role::Text)).bold()];
    if rest > 0 {
        spans.push(Span::raw(" "));
        spans.push(Span::raw(RULE.to_string().repeat(rest)).fg(paint.role(Role::Track)));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_heading_is_followed_by_an_empty_line() {
        let [name, gap] = lines("setup", 10, &Paint::PLAIN);
        assert_eq!(name.to_string(), "SETUP ────");
        assert_eq!(gap.width(), 0);
        assert_eq!(usize::from(HEIGHT), lines("setup", 10, &Paint::PLAIN).len());
    }

    #[test]
    fn fills_the_width_with_a_rule_after_the_name() {
        let line = heading("limits", 12, &Paint::PLAIN);
        assert_eq!(line.to_string(), "LIMITS ─────");
        assert_eq!(line.width(), 12);
    }

    #[test]
    fn a_width_with_no_room_for_a_rule_keeps_the_name_alone() {
        assert_eq!(heading("limits", 7, &Paint::PLAIN).to_string(), "LIMITS");
        assert_eq!(heading("limits", 3, &Paint::PLAIN).to_string(), "LIMITS");
    }
}
