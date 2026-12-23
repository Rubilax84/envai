//! How full a limit is, in one place for the list and the details: the
//! number, and the colour it is said in. The colour is never the only
//! word: the number stands beside it.

use ratatui::style::Color;

use super::paint::Paint;
use super::tones::Role;

/// From this share on, a limit is said in amber.
pub(super) const AMBER_AT: u8 = 60;
/// From this share on, in red.
pub(super) const RED_AT: u8 = 85;
/// Said where nothing tells how much of a limit is used.
pub(super) const UNKNOWN: &str = "—";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Level {
    Unknown,
    Low,
    Amber,
    Red,
}

impl Level {
    pub(super) fn of(percent: Option<u8>) -> Self {
        match percent {
            None => Level::Unknown,
            Some(share) if share >= RED_AT => Level::Red,
            Some(share) if share >= AMBER_AT => Level::Amber,
            Some(_) => Level::Low,
        }
    }

    /// Text in it, and the filled part of a gauge.
    pub(super) fn colour(self, paint: &Paint) -> Color {
        match self {
            Level::Unknown => paint.role(Role::Label),
            Level::Low => paint.role(Role::Low),
            Level::Amber => paint.role(Role::Amber),
            Level::Red => paint.role(Role::Red),
        }
    }

    /// The filled part of a gauge in a skin that draws it in the profile's own
    /// `hue` until the limit is near.
    pub(super) fn colour_from(self, hue: Color, paint: &Paint) -> Color {
        match self {
            Level::Low => hue,
            _ => self.colour(paint),
        }
    }

    /// The number beside a gauge that has the colour: bright until the limit
    /// is near.
    pub(super) fn of_number(self, paint: &Paint) -> Color {
        self.colour_from(paint.role(Role::Bright), paint)
    }
}

pub(super) fn said(percent: Option<u8>) -> String {
    percent.map_or_else(|| UNKNOWN.into(), |share| format!("{share}%"))
}

#[cfg(test)]
mod tests {
    use super::super::colours::Depth;
    use super::super::skin::drawn::BOTH;
    use super::*;

    #[test]
    fn amber_begins_at_60_and_red_at_85() {
        let level = |share| Level::of(Some(share));
        assert_eq!(level(0), Level::Low);
        assert_eq!(level(59), Level::Low);
        assert_eq!(level(60), Level::Amber);
        assert_eq!(level(84), Level::Amber);
        assert_eq!(level(85), Level::Red);
        assert_eq!(level(100), Level::Red);
        assert_eq!(Level::of(None), Level::Unknown);
    }

    #[test]
    fn each_level_has_the_colour_of_its_role() {
        // In this one no two of them are the same colour.
        let paint = Paint::new(&BOTH[1].tones, Depth::True);
        for (level, role) in [
            (Level::Unknown, Role::Label),
            (Level::Low, Role::Low),
            (Level::Amber, Role::Amber),
            (Level::Red, Role::Red),
        ] {
            assert_eq!(level.colour(&paint), paint.role(role), "{level:?}");
        }
    }

    #[test]
    fn a_gauge_in_the_profile_s_hue_takes_the_level_s_colour_from_amber_on() {
        let paint = Paint::new(&BOTH[1].tones, Depth::True);
        let hue = paint.hue(3);
        for (level, of_gauge, of_number) in [
            (Level::Unknown, paint.label(), paint.label()),
            (Level::Low, hue, paint.role(Role::Bright)),
            (Level::Amber, paint.straw(), paint.straw()),
            (Level::Red, paint.clay(), paint.clay()),
        ] {
            assert_eq!(level.colour_from(hue, &paint), of_gauge, "{level:?}");
            assert_eq!(level.of_number(&paint), of_number, "{level:?}");
        }
    }

    #[test]
    fn a_share_is_a_number_and_no_data_is_a_dash() {
        assert_eq!(said(Some(62)), "62%");
        assert_eq!(said(Some(100)), "100%");
        assert_eq!(said(None), "—");
    }
}
