//! The small shapes: words with no line round them, keys on a lighter ground
//! and gauges half a line high.

use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};

use super::limits::BesideTheClock;
use super::sessions::OneUnderAnother;
use crate::ui::dashboard::colours::Depth;
use crate::ui::dashboard::limit_rows::LimitRows;
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::sessions_view::SessionRows;
use crate::ui::dashboard::skin::shapes::{HELD, full_cells, key_and_air, titled};
use crate::ui::dashboard::skin::{Heading, Ornament};
use crate::ui::dashboard::tones::Role;

/// At the edge of what is selected.
pub(super) const BAR: &str = "▌";
const HALF: &str = "▄";
/// The part of a gauge that is left, where no colour tells it from the rest.
const THIN: &str = "▁";

pub(super) struct Quiet;

impl Ornament for Quiet {
    fn heading(&self, of: Heading, _: u16, paint: &Paint) -> Vec<Line<'static>> {
        let words = titled(of).fg(paint.role(Role::Bright)).bold();
        vec![Line::from(words), Line::raw("")]
    }

    fn cap(&self, key: &str, what: &str, paint: &Paint) -> Vec<Span<'static>> {
        let (named, air) = key_and_air(key);
        vec![
            Span::styled(format!(" {named} "), on_cap(paint)),
            format!("{air}{what}").fg(paint.role(Role::Text)),
        ]
    }

    fn gauge(&self, share: u8, width: usize, colour: Color, paint: &Paint) -> Line<'static> {
        let full = full_cells(share, width);
        let left = match paint.depth() {
            Depth::None => THIN,
            Depth::Indexed | Depth::True => HALF,
        };
        Line::from(vec![
            HALF.repeat(full).fg(colour),
            left.repeat(width - full).fg(paint.role(Role::Track)),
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
        vec![
            Span::styled(key, on_cap(paint)),
            format!("{HELD}{what}").fg(paint.role(Role::Text)),
        ]
    }

    fn limits(&self) -> &'static dyn LimitRows {
        &BesideTheClock
    }

    fn sessions(&self) -> &'static dyn SessionRows {
        &OneUnderAnother
    }
}

/// A key, and the open page's tab. In a terminal with no colour it is the
/// text turned inside out.
pub(super) fn on_cap(paint: &Paint) -> Style {
    let style = Style::new().add_modifier(Modifier::BOLD);
    match paint.depth() {
        Depth::None => style.add_modifier(Modifier::REVERSED),
        Depth::Indexed | Depth::True => style.fg(paint.role(Role::OnCap)).bg(paint.role(Role::Cap)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gauge_has_two_heights_only_where_no_colour_tells_them() {
        let said = |depth| {
            let paint = Paint::new(&super::super::TONES, depth);
            Quiet.gauge(40, 5, Color::Red, &paint).to_string()
        };
        assert_eq!(said(Depth::None), "▄▄▁▁▁");
        assert_eq!(said(Depth::True), "▄▄▄▄▄");
        assert_eq!(said(Depth::Indexed), "▄▄▄▄▄");
    }

    #[test]
    fn keys_set_one_under_another_begin_their_words_together() {
        let said = |key| Line::from(Quiet.cap(key, "open", &Paint::PLAIN)).to_string();
        assert_eq!(said("enter"), " enter  open");
        assert_eq!(said("u    "), " u      open");
    }

    #[test]
    fn a_key_in_a_dialog_is_not_torn_at_a_blank() {
        let hint = Quiet.hint("any other key", "cancels", &Paint::PLAIN);
        assert!(hint.iter().all(|span| !span.content.contains(' ')));
    }

    #[test]
    fn a_heading_is_its_words_and_air() {
        let of = |of| -> Vec<_> {
            let lines = Quiet.heading(of, 4, &Paint::PLAIN);
            lines.iter().map(Line::to_string).collect()
        };
        assert_eq!(
            of(Heading::Title("where it applies")),
            ["Where it applies", ""]
        );
        assert_eq!(of(Heading::Name("work")), ["work", ""]);
    }

    #[test]
    fn a_cap_without_colour_is_turned_inside_out() {
        let reversed = Modifier::REVERSED;
        assert!(on_cap(&Paint::PLAIN).add_modifier.contains(reversed));
        let paint = Paint::new(&super::super::TONES, Depth::True);
        let style = on_cap(&paint);
        assert!(!style.add_modifier.contains(reversed));
        assert_eq!(style.bg, Some(paint.role(Role::Cap)));
    }
}
