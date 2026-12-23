//! What a skin that shows the selected profile's sessions on its main screen
//! says of them: the ones at work, then the newest it had.

use crate::core::profile::Profile;
use crate::core::talks::has_history;
use crate::ui::dashboard::Seen;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::session_rows::{self, SessionRow};
use crate::ui::dashboard::talks::head;

/// The key of the page that has all of them, and what it is called.
pub(super) const HISTORY: (&str, &str) = ("h", "all history");
const OF: &str = "sessions of ";
const THIS: &str = "this session";

pub(super) struct SessionsSaid<'a> {
    name: &'a str,
    /// `2 working`, where any is.
    pub working: Option<String>,
    pub rows: Vec<SessionRow>,
    /// Said where there is no row.
    pub why_none: &'static str,
    pub restarts: Vec<String>,
    pub has_history: bool,
}

impl<'a> SessionsSaid<'a> {
    pub(super) fn of(screen: &Screen, profile: &'a Profile) -> Self {
        let seen = screen.seen;
        Self {
            name: &profile.name,
            working: working(seen, profile),
            rows: session_rows::of(seen, profile, screen.home),
            why_none: session_rows::why_none(seen, profile),
            restarts: session_rows::restarts(seen, profile),
            has_history: has_history(profile.agent),
        }
    }

    /// The words over them, in `width`: the profile's name gives way.
    pub(super) fn title(&self, width: usize) -> String {
        format!("{OF}{}", head(self.name, width.saturating_sub(OF.len())))
    }

    /// How many rows of `each` lines are shown in `lines`. A restart that is
    /// due is said before the oldest are listed.
    pub(super) fn fitting(&self, lines: usize, each: usize) -> usize {
        let room = lines.saturating_sub(self.restarts.len()) / each;
        self.rows.len().min(room.max(1))
    }
}

/// How many of the profile's sessions are at work, where any is.
pub(super) fn working(seen: &Seen, profile: &Profile) -> Option<String> {
    match seen.running(&profile.home).len() {
        0 => None,
        at_work => Some(format!("{at_work} working")),
    }
}

/// When it last wrote, or that it is the one envai was started from.
pub(super) fn age(session: &SessionRow) -> &str {
    match session.current {
        true => THIS,
        false => &session.age,
    }
}

#[cfg(test)]
mod tests {
    use super::super::SKINS;
    use super::super::drawn::board;
    use super::*;
    use crate::ui::dashboard::Depth;

    fn with_said<T>(name: &str, check: impl Fn(SessionsSaid) -> T) -> T {
        let board = board(name, SKINS[0], Depth::None);
        let screen = Screen::of(&board);
        check(SessionsSaid::of(&screen, screen.rows.current().unwrap()))
    }

    #[test]
    fn the_ones_at_work_are_counted_where_there_are_any() {
        let working = |name| with_said(name, |said| said.working);
        assert_eq!(working("at-work"), Some("3 working".into()));
        assert_eq!(working("browse"), None);
    }

    #[test]
    fn a_long_name_gives_way_to_what_it_stands_beside() {
        with_said("at-work", |said| {
            assert_eq!(said.title(40), "sessions of work");
            assert_eq!(said.title(16), "sessions of work");
            assert_eq!(said.title(15), "sessions of wo…");
        });
    }

    #[test]
    fn a_restart_takes_the_place_of_the_oldest_and_one_row_always_stays() {
        with_said("at-work", |said| {
            assert_eq!((said.rows.len(), said.restarts.len()), (4, 1));
            let of_one = [0, 1, 2, 4, 5, 9].map(|lines| said.fitting(lines, 1));
            assert_eq!(of_one, [1, 1, 1, 3, 4, 4]);
            let of_two = [2, 4, 5, 8, 9].map(|lines| said.fitting(lines, 2));
            assert_eq!(of_two, [1, 1, 2, 3, 4]);
        });
    }

    #[test]
    fn the_session_envai_was_started_from_says_so_in_place_of_its_age() {
        with_said("at-work", |said| {
            let ages: Vec<_> = said.rows.iter().map(age).collect();
            assert_eq!(ages, ["now", "this session", "4\u{a0}h", "1\u{a0}d"]);
        });
    }
}
