//! A limit beside the clock: how much of its window's time has passed, and
//! whether it is used slower or faster than that.

use std::time::SystemTime;

use ratatui::style::Color;

use super::paint::Paint;
use crate::core::utc::unix_seconds;

/// So many points either way are no difference.
const IN_STEP: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Speed {
    Slower,
    InStep,
    Faster,
}

impl Speed {
    pub(super) fn said(self) -> &'static str {
        match self {
            Self::Slower => "slower than the clock",
            Self::InStep => "in step with the clock",
            Self::Faster => "faster than the clock",
        }
    }

    pub(super) fn colour(self, paint: &Paint) -> Color {
        match self {
            Self::Slower => paint.moss(),
            Self::InStep => paint.label(),
            Self::Faster => paint.straw(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Pace {
    /// Of a hundred, never more.
    pub passed: u8,
    pub speed: Speed,
}

impl Pace {
    /// Of a window so many minutes long that resets at that second, `share`
    /// percent of it used. None where any of the three is not known, and for a
    /// window that has reset.
    pub(super) fn of(
        share: Option<u8>,
        minutes: Option<u64>,
        resets: Option<u64>,
        now: SystemTime,
    ) -> Option<Self> {
        let share = share?.min(100);
        let passed = passed(minutes?, resets?, now)?;
        let speed = match share.abs_diff(passed) {
            0..=IN_STEP => Speed::InStep,
            _ if share < passed => Speed::Slower,
            _ => Speed::Faster,
        };
        Some(Self { passed, speed })
    }
}

/// The part of the window's time that has passed, of a hundred. A reset
/// further away than the window is long is told of one that only begins.
fn passed(minutes: u64, resets: u64, now: SystemTime) -> Option<u8> {
    let left = i128::from(resets) - i128::from(unix_seconds(now));
    let length = i128::from(minutes) * 60;
    if left <= 0 || length == 0 {
        return None;
    }
    let passed = (length - left).max(0);
    u8::try_from((passed * 100 + length / 2) / length).ok()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const NOW: u64 = 1_796_000_000;
    const FIVE_HOURS: u64 = 300;

    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(NOW)
    }

    /// With so many minutes left of so many.
    fn at(minutes: u64, left: u64) -> Option<u8> {
        passed(minutes, NOW + left * 60, now())
    }

    #[test]
    fn the_passed_part_goes_from_none_to_all_and_no_further() {
        assert_eq!(at(FIVE_HOURS, 300), Some(0));
        assert_eq!(at(FIVE_HOURS, 124), Some(59));
        assert_eq!(at(FIVE_HOURS, 150), Some(50));
        assert_eq!(at(FIVE_HOURS, 1), Some(100), "to the nearest");
        assert_eq!(passed(FIVE_HOURS, NOW + 1, now()), Some(100));
        assert_eq!(at(FIVE_HOURS, 301), Some(0), "it is not before its start");
        assert_eq!(passed(FIVE_HOURS, u64::MAX, now()), Some(0));
        assert_eq!(passed(u64::MAX, NOW + 60, now()), Some(100));
    }

    #[test]
    fn a_window_that_has_reset_or_has_no_length_tells_nothing() {
        assert_eq!(at(FIVE_HOURS, 0), None);
        assert_eq!(passed(FIVE_HOURS, NOW - 1, now()), None);
        assert_eq!(at(0, 10), None);
    }

    #[test]
    fn five_points_either_way_are_in_step() {
        let speed = |share| {
            let half = Some(NOW + 150 * 60);
            Pace::of(Some(share), Some(FIVE_HOURS), half, now())
        };
        for (share, is) in [
            (0, Speed::Slower),
            (44, Speed::Slower),
            (45, Speed::InStep),
            (50, Speed::InStep),
            (55, Speed::InStep),
            (56, Speed::Faster),
            (255, Speed::Faster),
        ] {
            let wanted = Pace {
                passed: 50,
                speed: is,
            };
            assert_eq!(speed(share), Some(wanted), "{share}");
        }
        let over = Pace::of(Some(255), Some(FIVE_HOURS), Some(NOW + 1), now());
        assert_eq!(over.unwrap().speed, Speed::InStep, "full, at its end");
    }

    #[test]
    fn nothing_is_said_where_one_of_them_is_not_known() {
        let (share, minutes, resets) = (Some(10), Some(FIVE_HOURS), Some(NOW + 60));
        assert!(Pace::of(share, minutes, resets, now()).is_some());
        assert_eq!(Pace::of(None, minutes, resets, now()), None);
        assert_eq!(Pace::of(share, None, resets, now()), None);
        assert_eq!(Pace::of(share, minutes, None, now()), None);
    }

    #[test]
    fn it_is_said_in_green_in_quiet_and_in_amber() {
        use crate::ui::dashboard::{BOTH, Depth};
        let paint = Paint::new(&BOTH[1].tones, Depth::True);
        let of = |speed: Speed| (speed.said(), speed.colour(&paint));
        assert_eq!(of(Speed::Slower), ("slower than the clock", paint.moss()));
        assert_eq!(of(Speed::InStep), ("in step with the clock", paint.label()));
        assert_eq!(of(Speed::Faster), ("faster than the clock", paint.straw()));
    }
}
