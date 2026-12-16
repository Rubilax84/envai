//! How full a limit is, in one place for the list and the details: the
//! number, and the colour it is said in. The colour is never the only
//! word: the number stands beside it.

use ratatui::style::Color;

use super::colours::{Role, role};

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
    pub(super) fn colour(self) -> Color {
        match self {
            Level::Unknown => role(Role::Label),
            Level::Low => role(Role::Text),
            Level::Amber => role(Role::Amber),
            Level::Red => role(Role::Red),
        }
    }
}

pub(super) fn said(percent: Option<u8>) -> String {
    percent.map_or_else(|| UNKNOWN.into(), |share| format!("{share}%"))
}

#[cfg(test)]
mod tests {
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
    fn a_share_is_a_number_and_no_data_is_a_dash() {
        assert_eq!(said(Some(62)), "62%");
        assert_eq!(said(Some(100)), "100%");
        assert_eq!(said(None), "—");
    }
}
