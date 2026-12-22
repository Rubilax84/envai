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
    fn a_share_is_a_number_and_no_data_is_a_dash() {
        assert_eq!(said(Some(62)), "62%");
        assert_eq!(said(Some(100)), "100%");
        assert_eq!(said(None), "—");
    }
}
