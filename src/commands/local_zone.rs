//! How far the person's clock is from the universal time, asked of `date`
//! away from the screen: when the dashboard opens, and again each hour, as
//! the summer time may begin or the Mac may travel while it is open.

use std::time::{Duration, Instant, SystemTime};

use crate::core::aside::Aside;
use crate::core::local_time::{fits, shown};

const AGAIN: Duration = Duration::from_secs(60 * 60);

pub struct LocalZone {
    aside: Aside<(), Option<i64>>,
    asked: Option<Instant>,
}

impl LocalZone {
    pub fn start() -> Self {
        Self::asking(|| offset(&shown(SystemTime::now())))
    }

    /// `ask` tells the offset as it is now.
    pub(super) fn asking(ask: impl Fn() -> Option<i64> + Send + 'static) -> Self {
        Self {
            aside: Aside::start(move |()| ask()),
            asked: None,
        }
    }

    pub fn ask_due(&mut self) {
        if self.asked.is_none_or(|at| at.elapsed() >= AGAIN) {
            self.aside.give(());
            self.asked = Some(Instant::now());
        }
    }

    /// The seconds to add to the universal time, where they were just learnt.
    pub fn done(&self) -> Option<i64> {
        self.aside.done().into_iter().flatten().last()
    }
}

/// The seconds in the offset a moment ends with: `… +05:30`.
fn offset(moment: &str) -> Option<i64> {
    let zone = moment.rsplit(' ').next()?;
    if !fits(zone, "sdd:dd") {
        return None;
    }
    let number = |at: std::ops::Range<usize>| zone[at].parse::<i64>().ok();
    let seconds = number(1..3)? * 3600 + number(4..6)? * 60;
    Some(match zone.starts_with('-') {
        true => -seconds,
        false => seconds,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_offset_is_read_in_seconds_with_its_sign() {
        assert_eq!(offset("2026-12-17 12:53:18 +02:00"), Some(7200));
        assert_eq!(offset("2026-12-17 16:23:18 +05:30"), Some(19_800));
        assert_eq!(offset("2026-12-17 05:53:18 -09:30"), Some(-34_200));
        assert_eq!(offset("2026-12-17 10:53:18 +00:00"), Some(0));
        for broken in ["", "+0200", "2026-12-17 12:53:18", "12:53:18 02:00"] {
            assert_eq!(offset(broken), None, "{broken}");
        }
    }

    #[test]
    fn it_is_asked_once_and_not_again_within_the_hour() {
        let mut zone = LocalZone::start();
        assert_eq!(zone.done(), None, "nothing was asked");
        zone.ask_due();
        let asked = zone.asked;
        assert!(asked.is_some());
        zone.ask_due();
        assert_eq!(zone.asked, asked);
    }

    #[test]
    fn an_hour_later_it_is_asked_again() {
        let mut zone = LocalZone::start();
        let Some(long_ago) = Instant::now().checked_sub(AGAIN) else {
            return;
        };
        zone.asked = Some(long_ago);
        zone.ask_due();
        assert_ne!(zone.asked, Some(long_ago));
    }
}
