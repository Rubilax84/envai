//! Which windows the dashboard can show and where their shares came from.
use std::time::SystemTime;

use super::{Seen, level};
use crate::core::agent::AgentKind;
use crate::core::limits::{Limits, Window};
use crate::core::profile::Profile;
use crate::core::text::printable;
use crate::core::usage::{Reported, Usage};
use crate::core::utc;
use crate::ui::ago;

/// What a share of a window is a share of; said where one is.
const ABOUT_SHARE: &str = "an estimate from the last time the account was refused";
/// Said where Anthropic told both shares.
const ABOUT_TOLD: &str = "Anthropic's own count, the share Claude's /usage shows";
/// Said where no window was ever refused, so no share is known.
const ABOUT_DASH: &str = "— no refusal seen yet, so the share is not known";
/// The lengths every agent's windows have so far, in minutes.
const FIVE_HOURS: u64 = 300;
const WEEK: u64 = 10_080;
const NO_DATA: &str = "no limit data for this agent";

/// The sentence under the gauges, where one is needed.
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
    window: Option<String>,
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

fn has_reset(window: &Window, now: SystemTime) -> bool {
    window
        .resets
        .is_some_and(|resets| resets <= utc::unix_seconds(now))
}

impl Display<'_> {
    /// The window that is used most at `now`, the longer of two used alike.
    /// One that has reset tells nothing any more.
    pub(super) fn headline(&self, now: SystemTime) -> Headline {
        let told: Vec<(u8, u64, Option<String>)> = match self {
            Self::Claude(limits) => [
                (&limits.five_hours, FIVE_HOURS, "5 h"),
                (&limits.week, WEEK, "week"),
            ]
            .into_iter()
            .filter(|(window, ..)| !has_reset(window, now))
            .filter_map(|(window, minutes, name)| {
                Some((window.percent()?, minutes, Some(name.to_owned())))
            })
            .collect(),
            // Those that have reset were left out by `reported`.
            Self::Reported(rows, _) => rows
                .iter()
                .map(|window| (window.share(), window.minutes.unwrap_or(0), length(window)))
                .collect(),
            Self::Empty(_) => Vec::new(),
        };
        told.into_iter()
            .max_by_key(|(share, minutes, _)| (*share, *minutes))
            .map_or_else(Headline::default, |(share, _, window)| Headline {
                percent: Some(share),
                window,
            })
    }

    pub(super) fn rows(&self) -> u16 {
        match self {
            Self::Claude(_) => 2,
            Self::Reported(rows, _) => rows.len() as u16,
            Self::Empty(_) => 1,
        }
    }

    pub(super) fn note(&self, with_note: bool) -> Option<&str> {
        match self {
            Self::Claude(l) if with_note => about(l),
            Self::Reported(_, note) => Some(note),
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
        let of = |five_hours, week| said(&Display::Claude(&Limits { five_hours, week }));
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
        };
        assert_eq!(about(&capped), Some(ABOUT_SHARE));
        let refused = Limits {
            five_hours: Window {
                used: 60,
                reached: true,
                ..Window::default()
            },
            week: Window::default(),
        };
        assert_eq!(about(&refused), None, "a refusal needs no explaining");

        let told = Window {
            reported: Some(35),
            ..Window::default()
        };
        let both = Limits {
            five_hours: told,
            week: told,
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
}
