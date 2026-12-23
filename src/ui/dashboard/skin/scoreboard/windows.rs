//! Which of a profile's limits its card has room for, and in what words: the
//! tightest, the other of the same models beside it, and how many more.

use crate::ui::dashboard::limit_rows::LimitRow;
use crate::ui::dashboard::limits_display::{FIVE_HOURS, WEEK};

const HAS_RESET: &str = "has reset";
const UNKNOWN_LENGTH: &str = "unknown length";

pub(super) struct Windows<'a> {
    pub first: Window<'a>,
    pub second: Option<Window<'a>>,
    /// How many are left out.
    pub more: usize,
}

pub(super) struct Window<'a> {
    row: &'a LimitRow<'a>,
    /// What was told of it tells nothing any more.
    is_over: bool,
}

impl<'a> Windows<'a> {
    /// `order` has the places of the rows, the tightest first, without those
    /// that have reset. None where there is no row.
    pub(super) fn of(rows: &'a [LimitRow], order: &[usize]) -> Option<Self> {
        let over = (0..rows.len()).filter(|n| !order.contains(n));
        let over = over.map(|n| (n, true));
        let mut windows: Vec<_> = order
            .iter()
            .map(|n| (*n, false))
            .chain(over)
            .map(|(n, is_over)| Window {
                row: &rows[n],
                is_over,
            })
            .collect();
        if windows.is_empty() {
            return None;
        }
        let first = windows.remove(0);
        let of_the_same = |window: &Window| window.row.group() == first.row.group();
        let second = windows.iter().position(of_the_same).unwrap_or(0);
        let second = (!windows.is_empty()).then(|| windows.remove(second));
        Some(Self {
            first,
            second,
            more: windows.len(),
        })
    }
}

impl Window<'_> {
    pub(super) fn share(&self) -> Option<u8> {
        self.row.share.filter(|_| !self.is_over)
    }

    /// When it resets and what is counted in it, as much as `room` holds.
    pub(super) fn rest(&self, room: usize) -> String {
        match self.is_over {
            true => HAS_RESET.to_owned(),
            false => self.row.rest(room),
        }
    }

    /// `5 hours`, `week, Gemini`.
    pub(super) fn name(&self) -> String {
        let group = self.row.group();
        let length = match (self.row.minutes, &group) {
            (Some(FIVE_HOURS), _) => "5 hours".to_owned(),
            (Some(WEEK), _) => "week".to_owned(),
            (Some(minutes), _) => format!("{minutes} min"),
            // The agent's own name for it has the group in it.
            (None, Some(_)) => return self.row.name.trim_end().to_owned(),
            (None, None) => UNKNOWN_LENGTH.to_owned(),
        };
        match group {
            Some(group) => format!("{length}, {group}"),
            None => length,
        }
    }

    /// `of 5 hours`, `of the week`: what the share is a share of.
    pub(super) fn of_what(&self) -> String {
        let the = match self.row.minutes {
            Some(WEEK) => "the ",
            _ => "",
        };
        format!("of {the}{}", self.name())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use ratatui::style::Color;

    use super::*;
    use crate::core::usage::Reported;
    use crate::ui::dashboard::limit_rows;
    use crate::ui::dashboard::limits_display::Display;

    const NOW: u64 = 1_796_000_000;

    fn told(group: Option<&str>, minutes: Option<u64>, percent: f64) -> Reported {
        Reported {
            name: "monthly".into(),
            group: group.map(Into::into),
            percent,
            minutes,
            resets: Some(NOW + 3600),
        }
    }

    /// The names of the two in sight, and how many are not.
    fn shown(windows: &[Reported]) -> (Vec<String>, usize) {
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW);
        let display = Display::Reported(windows.iter().collect(), String::new());
        let rows = limit_rows::of(&display, now, Color::Reset);
        let of = Windows::of(&rows, &display.tightest_first(now)).unwrap();
        assert_eq!(of.first.share(), display.headline(now).percent);
        let both = [Some(of.first), of.second].into_iter().flatten();
        (both.map(|window| window.name()).collect(), of.more)
    }

    #[test]
    fn beside_the_tightest_stands_the_other_of_its_models() {
        let (gemini, other) = (Some("Gemini"), Some("Others"));
        let windows = [
            told(other, Some(FIVE_HOURS), 70.0),
            told(gemini, Some(FIVE_HOURS), 2.0),
            told(gemini, Some(WEEK), 80.0),
            told(other, Some(WEEK), 30.0),
        ];
        let names = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
        let both = names(&["week, Gemini", "5 hours, Gemini"]);
        assert_eq!(shown(&windows), (both, 2));
        let alone = names(&["week, Gemini", "5 hours, Others"]);
        assert_eq!(
            shown(&[windows[0].clone(), windows[2].clone()]),
            (alone.clone(), 0)
        );
        let third = told(Some("Third"), Some(WEEK), 30.0);
        let of_three = [windows[0].clone(), windows[2].clone(), third];
        assert_eq!(shown(&of_three), (alone, 1), "the tightest of the others");
        let one = names(&["week, Gemini"]);
        assert_eq!(shown(&windows[2..3]), (one, 0));
        assert!(Windows::of(&[], &[]).is_none());
    }

    #[test]
    fn a_window_is_named_by_its_length_or_as_its_agent_names_it() {
        let named = |group, minutes| shown(&[told(group, minutes, 5.0)]).0.remove(0);
        assert_eq!(named(None, Some(WEEK)), "week");
        assert_eq!(named(None, Some(90)), "90 min");
        assert_eq!(named(Some("Gemini"), None), "Gemini monthly");
        assert_eq!(named(None, None), "unknown length");
    }
}
