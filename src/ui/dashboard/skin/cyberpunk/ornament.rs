//! The small shapes: slabs that end in a slant, and gauges of upright cells.

use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};

use crate::ui::dashboard::colours::Depth;
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::skin::{Heading, Ornament};
use crate::ui::dashboard::tones::Role;

/// The end of a slab.
pub(super) const SLANT: &str = "◤";
/// Before what is selected, the full height of its line.
pub(super) const BAR: &str = "█";
const FULL: &str = "▮";
const EMPTY: &str = "▯";
const RULE: &str = "▁";
/// Lines in a dialog are wrapped at their blanks and lose those they begin
/// with: a slab is one word there.
const HELD: &str = "\u{a0}";

pub(super) struct Slanted;

impl Ornament for Slanted {
    fn heading(&self, of: Heading, _: u16, paint: &Paint) -> Vec<Line<'static>> {
        let words = match of {
            Heading::Title(words) => &capitalised(words),
            Heading::Name(name) => name,
        };
        vec![
            Line::from_iter(slab(format!(" {words}  "), paint)),
            Line::raw(""),
        ]
    }

    /// Where keys are set one under another they are as wide as the longest:
    /// the air for that stands after the slant.
    fn cap(&self, key: &str, what: &str, paint: &Paint) -> Vec<Span<'static>> {
        let named = key.trim_end();
        let air = " ".repeat(key.len() - named.len() + 1);
        let mut cap = Vec::from(slab(format!(" {named} "), paint));
        cap.push(format!("{air}{what}").fg(paint.role(Role::Text)));
        cap
    }

    fn gauge(&self, share: u8, width: usize, colour: Color, paint: &Paint) -> Line<'static> {
        let full = full_cells(share, width);
        Line::from(vec![
            FULL.repeat(full).fg(colour),
            EMPTY.repeat(width - full).fg(paint.role(Role::Track)),
        ])
    }

    fn bar(&self) -> &'static str {
        BAR
    }

    fn pointer(&self) -> &'static str {
        BAR
    }

    fn hint(&self, key: &str, what: &str, paint: &Paint) -> Vec<Span<'static>> {
        let key = format!(" {key} ").replace(' ', HELD);
        let mut cap = Vec::from(slab(key, paint));
        cap.push(format!("{HELD}{what}").fg(paint.role(Role::Text)));
        cap
    }

    fn rule(&self, width: u16, paint: &Paint) -> Line<'static> {
        Line::from(RULE.repeat(width.into()).fg(paint.accent()))
    }
}

/// What is written on a slab and the slab itself. In a terminal with no
/// colour it is the text turned inside out.
pub(super) fn on_slab(paint: &Paint) -> Style {
    let style = Style::new().add_modifier(Modifier::BOLD);
    match paint.depth() {
        Depth::None => style.add_modifier(Modifier::REVERSED),
        Depth::Indexed | Depth::True => style.fg(paint.role(Role::OnCap)).bg(paint.role(Role::Cap)),
    }
}

pub(super) fn slab(text: String, paint: &Paint) -> [Span<'static>; 2] {
    [
        Span::styled(text, on_slab(paint)),
        SLANT.fg(paint.role(Role::Cap)),
    ]
}

/// Something used is never drawn as nothing, nor something left as none.
fn full_cells(share: u8, width: usize) -> usize {
    match share {
        0 => 0,
        100.. => width,
        _ => {
            let most = width.saturating_sub(1).max(1);
            let nearest = (width * usize::from(share) + 50) / 100;
            nearest.clamp(1, most).min(width)
        }
    }
}

pub(super) fn capitalised(text: &str) -> String {
    let mut chars = text.chars();
    let first = chars.next().into_iter().flat_map(char::to_uppercase);
    first.chain(chars).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_used_and_what_is_left_are_both_seen() {
        assert_eq!(full_cells(0, 28), 0);
        assert_eq!(full_cells(1, 28), 1, "rounds to none");
        assert_eq!(full_cells(39, 28), 11);
        assert_eq!(full_cells(99, 28), 27, "rounds to all");
        assert_eq!(full_cells(100, 28), 28);
        assert_eq!(full_cells(255, 28), 28);
        assert_eq!((full_cells(50, 1), full_cells(50, 0)), (1, 0));
    }

    #[test]
    fn keys_set_one_under_another_end_their_slab_by_the_key() {
        let said = |key| Line::from(Slanted.cap(key, "open", &Paint::PLAIN)).to_string();
        assert_eq!(said("enter"), " enter ◤ open");
        assert_eq!(said("u    "), " u ◤     open");
    }

    #[test]
    fn a_title_begins_with_a_capital_and_a_name_as_it_is_written() {
        let said = |of| Slanted.heading(of, 0, &Paint::PLAIN)[0].to_string();
        let title = Heading::Title("sessions of work");
        assert_eq!(said(title), " Sessions of work  ◤");
        assert_eq!(said(Heading::Name("work")), " work  ◤");
        assert_eq!(said(Heading::Title("")), "   ◤");
    }

    #[test]
    fn a_slab_in_a_dialog_is_not_torn_at_a_blank() {
        let hint = Slanted.hint("any other key", "cancels", &Paint::PLAIN);
        assert!(hint.iter().all(|span| !span.content.contains(' ')));
    }

    #[test]
    fn a_slab_without_colour_is_turned_inside_out() {
        assert!(
            on_slab(&Paint::PLAIN)
                .add_modifier
                .contains(Modifier::REVERSED)
        );
        let painted = Paint::new(&super::super::TONES, Depth::True);
        let style = on_slab(&painted);
        assert!(!style.add_modifier.contains(Modifier::REVERSED));
        assert_eq!(style.bg, Some(painted.role(Role::Cap)));
    }
}
