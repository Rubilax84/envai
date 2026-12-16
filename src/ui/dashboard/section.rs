//! A part's heading on the main screen: its name in capitals and a rule to the
//! right edge. The parts must read apart without colour, and a lowercase muted
//! name looked like one more line of the part above it.

use ratatui::style::Stylize;
use ratatui::text::{Line, Span};

use super::colours::{Role, role};

const RULE: char = '─';

/// `name` in capitals, then a rule filling the rest of `width`.
pub(super) fn heading(name: &str, width: u16) -> Line<'static> {
    let name = name.to_uppercase();
    let rest = usize::from(width).saturating_sub(name.chars().count() + 1);
    let mut spans = vec![Span::raw(name).fg(role(Role::Text)).bold()];
    if rest > 0 {
        spans.push(Span::raw(" "));
        spans.push(Span::raw(RULE.to_string().repeat(rest)).fg(role(Role::Track)));
    }
    Line::from(spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_the_width_with_a_rule_after_the_name() {
        let line = heading("limits", 12);
        assert_eq!(line.to_string(), "LIMITS ─────");
        assert_eq!(line.width(), 12);
    }

    #[test]
    fn a_width_with_no_room_for_a_rule_keeps_the_name_alone() {
        assert_eq!(heading("limits", 7).to_string(), "LIMITS");
        assert_eq!(heading("limits", 3).to_string(), "LIMITS");
    }
}
