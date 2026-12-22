//! Which windows the dashboard can show and where their shares came from.
use super::{Seen, level};
use crate::core::agent::AgentKind;
use crate::core::limits::{Limits, Window};
use crate::core::profile::Profile;
use crate::core::usage::{Reported, Usage};
use crate::core::utc;
use crate::ui::ago;

/// What a share of a window is a share of; said where one is.
const ABOUT_SHARE: &str = "an estimate from the last time the account was refused";
/// Said where Anthropic told both shares.
const ABOUT_TOLD: &str = "Anthropic's own count, the share Claude's /usage shows";
/// Said where no window was ever refused, so no share is known.
const ABOUT_DASH: &str = "— no refusal seen yet, so the share is not known";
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

/// The one share the list has room for. Only the week's is named: the five
/// hours' is what stands there for every other profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Headline {
    FiveHours(Option<u8>),
    Week(u8),
}

impl Headline {
    pub(super) fn percent(self) -> Option<u8> {
        match self {
            Self::FiveHours(percent) => percent,
            Self::Week(percent) => Some(percent),
        }
    }

    pub(super) fn said(self) -> String {
        match self {
            Self::FiveHours(percent) => level::said(percent),
            Self::Week(percent) => format!("week {}", level::said(Some(percent))),
        }
    }
}

/// How much of a window the agent told of is used, in whole percent. What an
/// agent tells is not envai's to trust: a gauge has no place past full.
pub(super) fn share(window: &Reported) -> u8 {
    window.percent.round().clamp(0.0, 100.0) as u8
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
        AgentKind::Claude => seen
            .limits
            .get(&profile.home)
            .map_or_else(|| Display::Empty(NO_DATA.into()), Display::Claude),
        AgentKind::Codex | AgentKind::Antigravity => {
            reported(seen, profile, profile.agent.agent().title())
        }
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

impl Display<'_> {
    /// The share said beside the profile's name: the five hours', or the
    /// week's where the agent told no five hours. Of several groups of
    /// models, the one that is used most.
    pub(super) fn headline(&self) -> Headline {
        match self {
            Self::Claude(l) => Headline::FiveHours(l.five_hours.percent()),
            Self::Reported(rows, _) => {
                let fullest = |minutes| {
                    rows.iter()
                        .filter(|w| w.minutes == Some(minutes))
                        .map(|w| share(w))
                        .max()
                };
                match (fullest(300), fullest(10080)) {
                    (None, Some(week)) => Headline::Week(week),
                    (five_hours, _) => Headline::FiveHours(five_hours),
                }
            }
            Self::Empty(_) => Headline::FiveHours(None),
        }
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

    #[test]
    fn a_told_share_is_whole_and_never_past_empty_or_full() {
        for (percent, shown) in [
            (0.0, 0),
            (62.4, 62),
            (62.5, 63),
            (100.0, 100),
            (100.6, 100),
            (150.0, 100),
            (1e9, 100),
            (f64::INFINITY, 100),
            (-5.0, 0),
            (f64::NAN, 0),
        ] {
            assert_eq!(share(&told(300, percent)), shown, "{percent}");
        }
    }

    #[test]
    fn the_headline_of_an_overfull_window_is_full() {
        let of = |window: &Reported| Display::Reported(vec![window], String::new()).headline();
        assert_eq!(of(&told(300, 150.0)), Headline::FiveHours(Some(100)));
        assert_eq!(of(&told(10080, 150.0)), Headline::Week(100));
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
