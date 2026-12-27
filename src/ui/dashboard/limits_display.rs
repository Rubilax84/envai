//! Which windows the dashboard can show and where their shares came from.
use std::borrow::Cow;
use std::time::{Duration, SystemTime};

use super::{Seen, level};
use crate::core::agent::AgentKind;
use crate::core::limits::{Limits, Window};
use crate::core::profile::Profile;
use crate::core::text::printable;
use crate::core::usage::{Reported, Usage};
use crate::core::utc;
use crate::ui::{ago, limits as in_words};

/// What a share of a window is a share of; said where one is.
const ABOUT_SHARE: &str = "an estimate from the last time the account was refused";
/// Said where Anthropic told both shares.
const ABOUT_TOLD: &str = "Anthropic's own count, the share Claude's /usage shows";
/// Said where no window was ever refused, so no share is known.
const ABOUT_DASH: &str = "— no refusal seen yet, so the share is not known";
/// The lengths every agent's windows have so far, in minutes.
pub(super) const FIVE_HOURS: u64 = 300;
pub(super) const WEEK: u64 = 10_080;
const DAY: u64 = 1_440;
const NO_DATA: &str = "no limit data for this agent";

/// The sentence under the gauges, where one is needed, and how old what was
/// told is.
fn dated(limits: &Limits, now: SystemTime) -> Option<Cow<'static, str>> {
    let about = about(limits)?;
    Some(match in_words::age(limits, now) {
        Some(age) => format!("{about} · {age}").into(),
        None => about.into(),
    })
}

fn about(limits: &Limits) -> Option<&'static str> {
    if limits.is_reported() {
        return Some(ABOUT_TOLD);
    }
    let shares = [limits.five_hours.percent(), limits.week.percent()];
    let measured = |window: &Window| window.percent().is_some() && !window.reached;
    if shares.iter().all(Option::is_none) {
        return Some(ABOUT_DASH);
    }
    [limits.five_hours, limits.week]
        .iter()
        .any(measured)
        .then_some(ABOUT_SHARE)
}

/// The one share the list has room for: that of the tightest window, which is
/// what stops the person first.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Headline {
    /// None where no window's share is known.
    pub percent: Option<u8>,
    /// Which window it is, where the agent said.
    pub window: Option<String>,
}

impl Headline {
    /// `82% week`, the window named only where there is room for it.
    pub(super) fn said(&self, named: bool) -> String {
        let share = level::said(self.percent);
        match self.window.as_ref().filter(|_| named) {
            Some(window) => format!("{share} {window}"),
            None => share,
        }
    }
}

/// `5 h`, `week`: a window by its length, or by the name the agent gave a
/// limit of one group of models with no length told.
pub(super) fn length(window: &Reported) -> Option<String> {
    match window.minutes {
        Some(FIVE_HOURS) => Some("5 h".into()),
        Some(WEEK) => Some("week".into()),
        Some(minutes) => Some(format!("{minutes} min")),
        None if window.group.is_some() => Some(printable(&window.name)),
        None => None,
    }
}

/// Keep the source with its windows so estimates stay labelled.
pub(super) enum Display<'a> {
    Claude(&'a Limits),
    /// The windows the agent told, and the line on where they come from.
    Reported(Vec<&'a Reported>, String),
    Empty(String),
}

pub(super) fn display<'a>(seen: &'a Seen, profile: &Profile) -> Display<'a> {
    match profile.agent {
        AgentKind::Claude => seen.limits.get(&profile.home).map_or_else(
            || Display::Empty(none_of_claude(seen, profile)),
            Display::Claude,
        ),
        AgentKind::Codex | AgentKind::Antigravity => {
            reported(seen, profile, profile.agent.agent().title())
        }
    }
}

/// Nothing is said to be missing before it was looked for.
fn none_of_claude(seen: &Seen, profile: &Profile) -> String {
    match seen.usage.contains_key(&profile.home) {
        true => NO_DATA.into(),
        false => "reading Claude usage…".into(),
    }
}

/// What the agent called `title` last told of itself, or why there is nothing.
fn reported<'a>(seen: &'a Seen, profile: &Profile, title: &str) -> Display<'a> {
    let (observed, windows) = match seen.usage.get(&profile.home) {
        Some(Usage::Reported { observed, windows }) => (observed, windows),
        Some(Usage::Unavailable) => return Display::Empty(format!("cannot read {title} usage")),
        None => return Display::Empty(format!("reading {title} usage…")),
        _ => return Display::Empty(format!("no {title} report yet")),
    };
    let now = utc::unix_seconds(seen.now) as u64;
    let current: Vec<_> = windows
        .iter()
        .filter(|w| w.resets.is_none_or(|t| t > now))
        .collect();
    let at = utc::parse(&format!("{}Z", observed.trim_end_matches('Z')));
    if current.is_empty()
        || at.is_some_and(|t| {
            seen.now
                .duration_since(t)
                .is_ok_and(|d| d.as_secs() >= 7 * 86400)
        })
    {
        return Display::Empty(format!("{title} report out of date"));
    }
    let age = at.map_or_else(
        || "age unknown".into(),
        |t| format!("{} ago", ago::since(t, seen.now)),
    );
    Display::Reported(current, format!("{title}'s own report · {age}"))
}

/// One window as it is told of: which one, how full, and when it resets.
struct Told {
    /// Which of all the windows, those that have reset with them.
    place: usize,
    share: Option<u8>,
    minutes: u64,
    name: Option<String>,
    resets: Option<u64>,
}

/// Most used first, the longer of two used alike before the other.
fn tightest_first(mut told: Vec<Told>) -> Vec<Told> {
    told.sort_by_key(|told| (told.share, told.minutes));
    told.reverse();
    told
}

/// A column of a table of limits: the tightest of the windows that belong in
/// it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Column {
    /// None where no share is known.
    pub percent: Option<u8>,
    /// How long until it resets, where that is told.
    resets_in: Option<String>,
    /// Which window it is, where it is not the one the column is named by.
    window: Option<String>,
}

impl Column {
    /// `4 d 14 h`, and before it the window's own name where it has one.
    pub(super) fn resets(&self) -> String {
        let parts = [&self.window, &self.resets_in].map(|part| part.as_deref());
        parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
    }
}

fn has_reset(window: &Window, now: SystemTime) -> bool {
    window
        .resets
        .is_some_and(|resets| resets <= utc::unix_seconds(now))
}

impl Display<'_> {
    /// The window that is used most at `now`, the longer of two used alike.
    /// One that has reset tells nothing any more.
    pub(super) fn headline(&self, now: SystemTime) -> Headline {
        let first = tightest_first(self.told(now)).into_iter().next();
        first
            .filter(|told| told.share.is_some())
            .map_or_else(Headline::default, |told| Headline {
                percent: told.share,
                window: told.name,
            })
    }

    /// The places of the windows among those `limit_rows::of` makes rows of, in
    /// the order the headline chooses by. One that has reset is not there.
    pub(super) fn tightest_first(&self, now: SystemTime) -> Vec<usize> {
        let told = tightest_first(self.told(now));
        told.into_iter().map(|told| told.place).collect()
    }

    /// The windows shorter than a day, and the longer ones with those whose
    /// length is not told: each is in one of the two, so the tightest of all
    /// is in sight.
    pub(super) fn columns(&self, now: SystemTime) -> [Column; 2] {
        let (short, long): (Vec<_>, Vec<_>) = self
            .told(now)
            .into_iter()
            .partition(|told| (1..DAY).contains(&told.minutes));
        [short, long].map(|windows| {
            let tightest = windows.into_iter().max_by_key(|told| told.share);
            tightest.map_or_else(Column::default, |told| Column {
                percent: told.share,
                window: told
                    .name
                    .filter(|_| ![FIVE_HOURS, WEEK].contains(&told.minutes)),
                resets_in: told.resets.and_then(|at| {
                    let at = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(at))?;
                    Some(ago::since(now, at))
                }),
            })
        })
    }

    /// Every window that has not reset since it was read.
    fn told(&self, now: SystemTime) -> Vec<Told> {
        match self {
            Self::Claude(limits) => [
                (&limits.five_hours, FIVE_HOURS, "5 h"),
                (&limits.week, WEEK, "week"),
            ]
            .into_iter()
            .enumerate()
            .filter(|(_, (window, ..))| !has_reset(window, now))
            .map(|(place, (window, minutes, name))| Told {
                place,
                share: window.percent(),
                minutes,
                name: Some(name.to_owned()),
                resets: window.resets.and_then(|at| at.try_into().ok()),
            })
            .collect(),
            // Those that have reset were left out by `reported`.
            Self::Reported(rows, _) => rows
                .iter()
                .enumerate()
                .map(|(place, window)| Told {
                    place,
                    share: Some(window.share()),
                    minutes: window.minutes.unwrap_or(0),
                    name: length(window),
                    resets: window.resets,
                })
                .collect(),
            Self::Empty(_) => Vec::new(),
        }
    }

    pub(super) fn note(&self, with_note: bool, now: SystemTime) -> Option<Cow<'_, str>> {
        match self {
            Self::Claude(l) if with_note => dated(l, now),
            Self::Reported(_, note) => Some(note.into()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(minutes: u64, percent: f64) -> Reported {
        Reported {
            name: "window".into(),
            group: None,
            percent,
            minutes: Some(minutes),
            resets: None,
        }
    }

    const NOW: i64 = 1_796_000_000;

    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(NOW as u64)
    }

    fn said(display: &Display) -> String {
        display.headline(now()).said(true)
    }

    #[test]
    fn the_headline_is_the_fullest_window_and_of_two_alike_the_longer() {
        let of = |windows: &[Reported]| {
            said(&Display::Reported(windows.iter().collect(), String::new()))
        };
        assert_eq!(of(&[told(300, 2.0), told(10_080, 82.0)]), "82% week");
        assert_eq!(of(&[told(300, 35.0), told(10_080, 12.0)]), "35% 5 h");
        assert_eq!(of(&[told(10_080, 40.0), told(300, 40.0)]), "40% week");
        assert_eq!(of(&[told(300, 40.0), told(10_080, 40.0)]), "40% week");
        // They say the same, so they are the same.
        assert_eq!(of(&[told(300, 40.4), told(10_080, 40.0)]), "40% week");
        assert_eq!(of(&[told(300, 150.0)]), "100% 5 h", "never past full");
        assert_eq!(of(&[]), "—");
    }

    #[test]
    fn a_window_is_named_by_its_length_else_by_its_group_s_name_else_not_at_all() {
        let with = |minutes, group: Option<&str>| Reported {
            minutes,
            group: group.map(str::to_owned),
            ..told(0, 7.0)
        };
        let of = |window: Reported| said(&Display::Reported(vec![&window], String::new()));
        assert_eq!(of(with(Some(60), None)), "7% 60 min");
        assert_eq!(
            of(with(Some(300), Some("Gemini"))),
            "7% 5 h",
            "not the group"
        );
        assert_eq!(of(with(None, Some("Gemini"))), "7% window");
        assert_eq!(of(with(None, None)), "7%");
    }

    #[test]
    fn claudes_headline_counts_what_is_known_and_has_not_reset() {
        let window = |reported, resets| Window {
            reported,
            resets,
            ..Window::default()
        };
        let of = |five_hours, week| {
            said(&Display::Claude(&Limits {
                five_hours,
                week,
                observed: None,
            }))
        };
        let later = Some(NOW + 1);
        assert_eq!(
            of(window(Some(92), later), window(Some(40), None)),
            "92% 5 h"
        );
        assert_eq!(
            of(window(Some(9), later), window(Some(40), None)),
            "40% week"
        );
        assert_eq!(
            of(window(Some(40), None), window(Some(40), None)),
            "40% week"
        );
        for past in [NOW - 1, NOW] {
            let reset = window(Some(92), Some(past));
            assert_eq!(of(reset, window(Some(40), later)), "40% week");
            assert_eq!(of(reset, window(Some(99), Some(past))), "—");
        }
        assert_eq!(of(window(None, None), window(Some(3), None)), "3% week");
        assert_eq!(of(window(None, None), window(None, None)), "—");
        assert_eq!(said(&Display::Empty("none".into())), "—");
    }

    #[test]
    fn without_room_the_share_is_said_alone() {
        let window = told(300, 35.0);
        let headline = Display::Reported(vec![&window], String::new()).headline(now());
        assert_eq!(headline.said(false), "35%");
    }

    #[test]
    fn the_note_tells_where_a_share_comes_from_or_why_there_is_none() {
        let none = Limits::default();
        assert_eq!(about(&none), Some(ABOUT_DASH));
        let capped = Limits {
            five_hours: Window {
                used: 60,
                cap: Some(100),
                ..Window::default()
            },
            week: Window::default(),
            observed: None,
        };
        assert_eq!(about(&capped), Some(ABOUT_SHARE));
        let refused = Limits {
            five_hours: Window {
                used: 60,
                reached: true,
                ..Window::default()
            },
            week: Window::default(),
            observed: None,
        };
        assert_eq!(about(&refused), None, "a refusal needs no explaining");

        let told = Window {
            reported: Some(35),
            ..Window::default()
        };
        let both = Limits {
            five_hours: told,
            week: told,
            observed: None,
        };
        assert_eq!(about(&both), Some(ABOUT_TOLD));
        let half = Limits {
            week: Window {
                used: 60,
                cap: Some(100),
                ..Window::default()
            },
            ..both
        };
        assert_eq!(about(&half), Some(ABOUT_SHARE), "half told is an estimate");
    }

    #[test]
    fn what_was_told_a_while_ago_is_noted_with_its_age() {
        let window = Window {
            reported: Some(35),
            ..Window::default()
        };
        let mut limits = Limits {
            five_hours: window,
            week: window,
            observed: Some(NOW - 240),
        };
        let note = |limits: &Limits, with_note| {
            let limits = Display::Claude(limits);
            limits.note(with_note, now()).map(Cow::into_owned)
        };
        let aged = format!("{ABOUT_TOLD} · 4\u{a0}min ago");
        assert_eq!(note(&limits, true), Some(aged));
        assert_eq!(note(&limits, false), None, "no room for it");
        limits.observed = Some(NOW);
        assert_eq!(note(&limits, true).as_deref(), Some(ABOUT_TOLD));
        assert_eq!(note(&Limits::default(), true).as_deref(), Some(ABOUT_DASH));
    }

    /// What it says of its reset, the blanks that hold together made plain.
    fn spaced(column: &Column) -> String {
        column.resets().replace('\u{a0}', " ")
    }

    #[test]
    fn a_column_has_the_tightest_of_its_windows_and_when_it_resets() {
        let of = |windows: &[Reported]| {
            let [short, long] =
                Display::Reported(windows.iter().collect(), String::new()).columns(now());
            let said = |column: Column| (column.percent, spaced(&column));
            (said(short), said(long))
        };
        let resets = |window: Reported, secs: i64| Reported {
            resets: Some((NOW + secs) as u64),
            ..window
        };
        let none = (None, String::new());
        assert_eq!(of(&[]), (none.clone(), none.clone()));
        let five_hours = resets(told(300, 11.0), 2 * 3600);
        let week = resets(told(10_080, 40.0), 3 * 86_400);
        assert_eq!(
            of(&[five_hours.clone(), week.clone()]),
            ((Some(11), "2 h".into()), (Some(40), "3 d".into()))
        );
        assert_eq!(
            of(&[five_hours, told(60, 80.0), week]).0,
            (Some(80), "60 min".into()),
            "it is named where it is not the column's own, and has no reset"
        );
        assert_eq!(of(&[told(DAY - 1, 7.0)]).1, none);
        let day = resets(told(DAY, 7.0), 3600);
        assert_eq!(
            of(&[day]),
            (none.clone(), (Some(7), "1440 min · 1 h".into()))
        );
        let unnamed = Reported {
            minutes: None,
            group: Some("Gemini".into()),
            ..told(0, 7.0)
        };
        assert_eq!(of(&[unnamed]), (none, (Some(7), "window".into())));
    }

    #[test]
    fn claude_s_columns_leave_out_what_has_reset() {
        let window = |percent, resets| Window {
            reported: Some(percent),
            resets: Some(NOW + resets),
            ..Window::default()
        };
        let limits = Limits {
            five_hours: window(92, 0),
            week: window(40, 60),
            observed: None,
        };
        let [short, long] = Display::Claude(&limits).columns(now());
        assert_eq!(short, Column::default());
        assert_eq!((long.percent, spaced(&long)), (Some(40), "1 min".into()));
        let empty = Display::Empty("none".into()).columns(now());
        assert_eq!(empty, [Column::default(), Column::default()]);
    }

    #[test]
    fn the_places_go_from_the_tightest_and_leave_out_what_has_reset() {
        let window = |percent, resets| Window {
            reported: percent,
            resets: Some(NOW + resets),
            ..Window::default()
        };
        let of = |five_hours, week| {
            let limits = Limits {
                five_hours,
                week,
                observed: None,
            };
            Display::Claude(&limits).tightest_first(now())
        };
        let some = |percent, resets| window(Some(percent), resets);
        assert_eq!(of(some(92, 60), some(40, 60)), [0, 1]);
        assert_eq!(of(some(40, 60), some(92, 60)), [1, 0]);
        assert_eq!(of(some(40, 60), some(40, 60)), [1, 0], "the longer first");
        assert_eq!(of(some(92, 0), some(40, 60)), [1], "its place is kept");
        assert_eq!(of(some(92, 0), some(40, 0)), [0; 0]);
        assert_eq!(of(window(None, 60), some(0, 60)), [1, 0]);
        let windows = [told(300, 5.0), told(DAY, 80.0), told(10_080, 30.0)];
        let told = Display::Reported(windows.iter().collect(), String::new());
        assert_eq!(told.tightest_first(now()), [1, 2, 0]);
        let empty = Display::Empty("none".into());
        assert_eq!(empty.tightest_first(now()), [0; 0]);
    }
}
