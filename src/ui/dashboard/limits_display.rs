//! Which windows the dashboard can show and where their shares came from.
use super::Seen;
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

/// Keep the source with its windows so estimates stay labelled.
pub(super) enum Display<'a> {
    Claude(&'a Limits),
    Codex(Vec<&'a Reported>, String),
    Empty(&'static str),
}

pub(super) fn display<'a>(seen: &'a Seen, profile: &Profile) -> Display<'a> {
    match profile.agent {
        AgentKind::Claude => {
            return seen
                .limits
                .get(&profile.home)
                .map_or(Display::Empty(NO_DATA), Display::Claude);
        }
        AgentKind::Antigravity => return Display::Empty(NO_DATA),
        AgentKind::Codex => {}
    }
    let (observed, windows) = match seen.usage.get(&profile.home) {
        Some(Usage::Reported { observed, windows }) => (observed, windows),
        Some(Usage::Unavailable) => return Display::Empty("cannot read Codex usage"),
        None => return Display::Empty("reading Codex usage…"),
        _ => return Display::Empty("no Codex report yet"),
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
        return Display::Empty("Codex report out of date");
    }
    let age = at.map_or_else(
        || "age unknown".into(),
        |t| format!("{} ago", ago::since(t, seen.now)),
    );
    Display::Codex(current, format!("Codex's own report · {age}"))
}

impl Display<'_> {
    pub(super) fn five_hours(&self) -> Option<u8> {
        match self {
            Self::Claude(l) => l.five_hours.percent(),
            Self::Codex(rows, _) => rows
                .iter()
                .find(|w| w.minutes == Some(300))
                .map(|w| w.percent.round() as u8),
            Self::Empty(_) => None,
        }
    }

    pub(super) fn rows(&self) -> u16 {
        match self {
            Self::Claude(_) => 2,
            Self::Codex(rows, _) => rows.len() as u16,
            Self::Empty(_) => 1,
        }
    }

    pub(super) fn note(&self, with_note: bool) -> Option<&str> {
        match self {
            Self::Claude(l) if with_note => about(l),
            Self::Codex(_, note) => Some(note),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
