//! What the ornaments of several skins are made by, whatever they look like.

use ratatui::layout::Rect;

use super::Heading;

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
}
