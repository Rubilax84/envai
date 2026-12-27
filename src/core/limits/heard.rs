//! What a profile's Claude told of its limits, when it was asked, and when
//! to ask it again: a question starts the whole of it and takes seconds.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use super::windows::{FIVE_HOURS, Limits};

/// How soon Claude is asked again where it told nothing. Its login may lie
/// behind a locked Keychain, which asks the person each time.
const PAUSE: Duration = Duration::from_secs(10 * 60);
/// The longest what it told stands while nothing newer can be had: a five
/// hours whose reset was not told is another one by then.
const STANDS: i64 = FIVE_HOURS;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Heard {
    /// When it was last asked, answered or not, in seconds of the Unix time.
    asked: i64,
    /// It told nothing then.
    silent: bool,
    /// What it told last.
    told: Option<Limits>,
}

impl Heard {
    /// Whether to ask at `now`: it was asked `again` ago or more (or ahead,
    /// by a clock set back), or a window it told of has reset since. Where it
    /// told nothing it is left alone for `PAUSE`.
    pub(super) fn is_due(&self, now: i64, again: Duration) -> bool {
        let wait = if self.silent { PAUSE } else { again };
        let reset_since = self
            .told
            .is_some_and(|told| told.outdated_at(now) && !told.outdated_at(self.asked));
        !is_within(self.asked, now, wait) || reset_since
    }

    /// It was asked at `now`, and told `told`; what it told before is kept
    /// where that is nothing.
    pub(super) fn hear(&mut self, told: Option<Limits>, now: i64) {
        self.asked = now;
        self.silent = told.is_none();
        self.told = told.or(self.told);
    }

    /// What it told last, while it stands and no window of it has reset.
    pub(super) fn standing(&self, now: i64) -> Option<Limits> {
        self.told.filter(|told| {
            let age = told.observed.map(|at| now - at);
            age.is_some_and(|age| (0..STANDS).contains(&age)) && !told.outdated_at(now)
        })
    }
}

/// Whether `then` is less than `wait` before `now`, and not after it.
pub(super) fn is_within(then: i64, now: i64, wait: Duration) -> bool {
    let wait = i64::try_from(wait.as_secs()).unwrap_or(i64::MAX);
    (0..wait).contains(&(now - then))
}
