//! What the ornaments of several skins are made by, whatever they look like.

use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use super::Heading;
use crate::ui::dashboard::colours::Depth;
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::tones::Role;

/// Lines in a dialog are wrapped at their blanks and lose those they begin
/// with: a key drawn in a shape of its own is held together by these.
pub(super) const HELD: &str = "\u{a0}";

/// Something used is never drawn as nothing, nor something left as none.
pub(super) fn full_cells(share: u8, width: usize) -> usize {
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

/// A title begins with a capital, a name as it is written.
pub(super) fn titled(of: Heading) -> String {
    match of {
        Heading::Title(words) => capitalised(words),
        Heading::Name(name) => name.to_owned(),
    }
}

/// A heading with no shape of its own: bright words over a line of air.
pub(super) fn words_over_air(of: Heading, paint: &Paint) -> Vec<Line<'static>> {
    let words = titled(of).fg(paint.role(Role::Bright)).bold();
    vec![Line::from(words), Line::raw("")]
}

/// A key told from what it does by its weight alone.
pub(super) fn bare_key(key: &str, what: &str, paint: &Paint) -> Vec<Span<'static>> {
    vec![
        key.to_owned().fg(paint.role(Role::Bright)).bold(),
        format!(" {what}").fg(paint.label()),
    ]
}

const HALF: &str = "▄";
/// The part of a gauge that is left, where no colour tells it from the rest.
const THIN: &str = "▁";

/// A gauge half a line high.
pub(super) fn low_gauge(share: u8, width: usize, colour: Color, paint: &Paint) -> Line<'static> {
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

/// Where keys are set one under another they are as wide as the longest: the
/// key alone, and the air that stands between its shape and its words.
pub(super) fn key_and_air(key: &str) -> (&str, String) {
    let named = key.trim_end();
    (named, " ".repeat(key.len() - named.len() + 1))
}

/// `area` without its first `x` cells.
pub(super) fn after(area: Rect, x: u16) -> Rect {
    let x = x.min(area.width);
    Rect {
        x: area.x + x,
        width: area.width - x,
        ..area
    }
}

/// What is left of the line `y` of `area` after its first `x` cells; empty
/// where `area` has no such line.
pub(super) fn spot(area: Rect, x: u16, y: u16) -> Rect {
    let row = Rect {
        y: area.y.saturating_add(y),
        height: 1,
        ..area
    };
    after(row, x).intersection(area)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::dashboard::{Look, SKINS};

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
    fn a_title_has_a_capital_and_a_name_its_own_letters() {
        assert_eq!(titled(Heading::Title("élan of work")), "Élan of work");
        assert_eq!(titled(Heading::Name("work")), "work");
        assert_eq!(titled(Heading::Title("")), "");
    }

    #[test]
    fn a_padded_key_gives_its_blanks_to_the_air() {
        assert_eq!(key_and_air("enter"), ("enter", " ".into()));
        assert_eq!(key_and_air("u    "), ("u", "     ".into()));
    }

    #[test]
    fn what_is_after_the_end_is_empty() {
        let area = Rect::new(2, 1, 10, 3);
        assert_eq!(after(area, 4), Rect::new(6, 1, 6, 3));
        assert_eq!(after(area, 40), Rect::new(12, 1, 0, 3));
    }

    #[test]
    fn a_spot_is_one_line_of_its_area_and_none_beyond_it() {
        let area = Rect::new(2, 1, 10, 3);
        assert_eq!(spot(area, 4, 2), Rect::new(6, 3, 6, 1));
        assert!(spot(area, 4, 3).is_empty());
        assert!(spot(area, 10, 0).is_empty());
    }

    #[test]
    fn a_gauge_half_a_line_high_is_as_wide_as_it_is_told() {
        let of = |share, depth| {
            let paint = Look::new(SKINS, SKINS[0], depth).paint;
            let line = low_gauge(share, 10, Color::Red, &paint);
            let track = paint.role(Role::Track);
            assert_eq!(line.spans[0].style.fg, Some(Color::Red));
            assert_eq!(line.spans[1].style.fg, Some(track));
            line.to_string()
        };
        assert_eq!(of(40, Depth::True), "▄".repeat(10));
        assert_eq!(of(40, Depth::Indexed), "▄".repeat(10));
        assert_eq!(of(40, Depth::None), "▄▄▄▄▁▁▁▁▁▁");
        assert_eq!(of(100, Depth::None), "▄".repeat(10));
    }

    #[test]
    fn a_bare_heading_has_air_under_it_and_a_bare_key_its_words_beside_it() {
        let paint = Look::new(SKINS, SKINS[0], Depth::True).paint;
        let heading = words_over_air(Heading::Title("work"), &paint);
        let said: Vec<_> = heading.iter().map(Line::to_string).collect();
        assert_eq!(said, ["Work", ""]);
        let [key, what] = &bare_key("u", "use here", &paint)[..] else {
            panic!("a key and its words");
        };
        assert_eq!((&*key.content, &*what.content), ("u", " use here"));
        assert_eq!(key.style.fg, Some(paint.role(Role::Bright)));
        assert_eq!(what.style.fg, Some(paint.label()));
    }
}
