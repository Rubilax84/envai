//! The limits of the selected profile: a gauge for the five hours and one
//! for the week, each with its share, its tokens and when it resets. The
//! colour follows `level`; the numbers say the same in words.

use std::time::SystemTime;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{LineGauge, Paragraph, Wrap};

use super::colours::{Role, role};
use super::level::{self, Level};
use super::section::{self, heading};
use crate::core::limits::{Limits, Window};
use crate::ui::limits::{resets_in, tokens};

const LIMITS: &str = "limits";
const NAME: u16 = 5;
const SHARE: u16 = 5;
const GAUGE: u16 = 22;
const GAP: u16 = 2;
/// The filled part of a gauge is heavy, the empty part light: the gauge reads
/// in a terminal with no colour too.
const FILLED: &str = "━";
const EMPTY: &str = "─";
/// What a share of a window is a share of; said where one is.
const ABOUT_SHARE: &str = "an estimate from the last time the account was refused";
/// Said where Anthropic told both shares.
const ABOUT_TOLD: &str = "Anthropic's own count, the share Claude's /usage shows";
/// Said where no window was ever refused, so no share is known.
const ABOUT_DASH: &str = "— no refusal seen yet, so the share is not known";
const NO_DATA: &str = "no limit data for this agent";
const NO_MESSAGE: &str = "no message in it";
const RESET_UNKNOWN: &str = "reset unknown";
const REACHED: &str = "reached";

/// The sentence under the gauges, where one is needed.
pub(super) fn about(limits: &Limits) -> Option<&'static str> {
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

/// Lines the section takes at a width, label and note included.
pub(super) fn height(limits: Option<&Limits>, width: u16, with_note: bool) -> u16 {
    let Some(limits) = limits else {
        return section::HEIGHT + 1;
    };
    let note = about(limits).filter(|_| with_note).map_or(0, |note| {
        Paragraph::new(note)
            .wrap(Wrap { trim: true })
            .line_count(width) as u16
    });
    section::HEIGHT + 2 + note
}

pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    limits: Option<&Limits>,
    now: SystemTime,
    with_note: bool,
) {
    let label = Style::new().fg(role(Role::Label));
    let Some(limits) = limits else {
        let parts = [Constraint::Length(section::HEIGHT), Constraint::Length(1)];
        let rows = Layout::vertical(parts).split(area);
        frame.render_widget(heading(LIMITS, rows[0].width), rows[0]);
        frame.render_widget(Paragraph::new(NO_DATA).style(label), rows[1]);
        return;
    };
    let note = about(limits).filter(|_| with_note).unwrap_or_default();
    let note_height =
        height(Some(limits), area.width, with_note).saturating_sub(section::HEIGHT + 2);
    let parts = [
        Constraint::Length(section::HEIGHT),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(note_height),
    ];
    let rows = Layout::vertical(parts).split(area);
    frame.render_widget(heading(LIMITS, rows[0].width), rows[0]);
    window_row(
        frame,
        rows[1],
        "5 h",
        &limits.five_hours,
        now,
        Unknown::NoMessage,
    );
    window_row(frame, rows[2], "week", &limits.week, now, Unknown::Reset);
    let note = Paragraph::new(note).style(label).wrap(Wrap { trim: true });
    frame.render_widget(note, rows[3]);
}

/// What a window with no reset says in place of one.
#[derive(Clone, Copy)]
enum Unknown {
    NoMessage,
    Reset,
}

fn window_row(
    frame: &mut Frame,
    area: Rect,
    name: &str,
    window: &Window,
    now: SystemTime,
    unknown: Unknown,
) {
    let percent = window.percent();
    let level = Level::of(percent);
    let parts = [
        Constraint::Length(NAME),
        Constraint::Max(GAUGE),
        Constraint::Length(SHARE),
        Constraint::Fill(1),
    ];
    let [name_area, gauge_area, share_area, rest_area] =
        Layout::horizontal(parts).spacing(GAP).areas(area);
    let label = Style::new().fg(role(Role::Label));
    frame.render_widget(Paragraph::new(name.to_owned()).style(label), name_area);
    let gauge = LineGauge::default()
        .filled_symbol(FILLED)
        .unfilled_symbol(EMPTY)
        .filled_style(Style::new().fg(level.colour()))
        .unfilled_style(Style::new().fg(role(Role::Track)))
        .label(Line::raw(""))
        .ratio(f64::from(percent.unwrap_or(0)) / 100.0);
    frame.render_widget(gauge, gauge_area);
    let share = Span::raw(level::said(percent)).fg(level.colour()).bold();
    frame.render_widget(Paragraph::new(share).right_aligned(), share_area);
    let said = rest(window, now, unknown, rest_area.width.into());
    let said = Paragraph::new(said).style(label);
    frame.render_widget(said, rest_area);
}

/// `1.2M tokens · resets in 2 h`; where that does not fit, whole parts go
/// and no word is cut: `1.2M · 2 h`, then `2 h`, then nothing.
fn rest(window: &Window, now: SystemTime, unknown: Unknown, room: usize) -> String {
    if window.reported.is_some() {
        return told(window, now, room);
    }
    let resets = resets_in(window, now);
    if window.used == 0
        && matches!(unknown, Unknown::NoMessage)
        && resets.is_none()
        && !window.reached
    {
        return fitting([NO_MESSAGE.to_owned()], room);
    }
    let ends = resets.unwrap_or_else(|| match unknown {
        Unknown::NoMessage => String::new(),
        Unknown::Reset => RESET_UNKNOWN.into(),
    });
    let state = match window.reached {
        true => format!("{REACHED} · "),
        false => String::new(),
    };
    let used = tokens(window.used);
    let join = |used: &str, ends: &str| match ends.is_empty() {
        true => format!("{state}{used}"),
        false => format!("{state}{used} · {ends}"),
    };
    let short_used = used.strip_suffix(TOKENS).unwrap_or(&used).to_owned();
    let short_ends = ends.strip_prefix(RESETS_IN).unwrap_or(&ends).to_owned();
    fitting(
        [
            join(&used, &ends),
            join(&short_used, &short_ends),
            format!("{state}{short_ends}")
                .trim_end_matches(" · ")
                .to_owned(),
            state.trim_end_matches([' ', '·']).to_owned(),
        ],
        room,
    )
}

/// A window Anthropic told: its share is the gauge's, so only the state
/// and the reset are said, `reached · resets in 2 h`, cut as `rest` cuts.
fn told(window: &Window, now: SystemTime, room: usize) -> String {
    let ends = resets_in(window, now).unwrap_or_else(|| RESET_UNKNOWN.into());
    let short_ends = ends.strip_prefix(RESETS_IN).unwrap_or(&ends).to_owned();
    let state = |ends: &str| match window.reached {
        true => format!("{REACHED} · {ends}"),
        false => ends.to_owned(),
    };
    let last = match window.reached {
        true => REACHED.to_owned(),
        false => String::new(),
    };
    fitting([state(&ends), state(&short_ends), last], room)
}

const TOKENS: &str = " tokens";
const RESETS_IN: &str = "resets in ";

/// The first that fits, the fullest first; none, nothing.
fn fitting(options: impl IntoIterator<Item = String>, room: usize) -> String {
    options
        .into_iter()
        .find(|text| text.chars().count() <= room)
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const NOW: u64 = 1_796_000_000;

    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(NOW)
    }

    fn window(used: u64, resets: Option<i64>, cap: Option<u64>, reached: bool) -> Window {
        Window {
            used,
            resets,
            cap,
            reached,
            reported: None,
        }
    }

    const WIDE: usize = 60;

    #[test]
    fn where_it_does_not_fit_whole_parts_go_and_no_word_is_cut() {
        let soon = Some(NOW as i64 + 2 * 3600 + 600);
        let w = window(300_000, soon, None, false);
        let at = |room| rest(&w, now(), Unknown::Reset, room);
        assert_eq!(at(34), "300k tokens · resets in 2\u{a0}h 10\u{a0}min");
        assert_eq!(
            at(32),
            "300k · 2\u{a0}h 10\u{a0}min",
            "words of the labels go first"
        );
        assert_eq!(at(17), "300k · 2\u{a0}h 10\u{a0}min");
        assert_eq!(at(16), "2\u{a0}h 10\u{a0}min", "then the tokens");
        assert_eq!(at(10), "2\u{a0}h 10\u{a0}min");
        assert_eq!(at(9), "", "then all of it");
        let unknown = window(12_000, None, None, false);
        assert_eq!(rest(&unknown, now(), Unknown::Reset, 13), "reset unknown");
        assert_eq!(rest(&unknown, now(), Unknown::NoMessage, 5), "12k");
        let reached = window(5, soon, None, true);
        assert_eq!(
            rest(&reached, now(), Unknown::Reset, 12),
            "reached",
            "the state outlasts the rest"
        );
    }

    #[test]
    fn a_window_says_its_tokens_and_its_reset_or_that_it_has_none() {
        let soon = Some(NOW as i64 + 2 * 3600);
        let text = |w: Window, unknown| rest(&w, now(), unknown, WIDE);
        assert_eq!(
            text(window(1_250_000, soon, None, false), Unknown::NoMessage),
            "1.2M tokens · resets in 2\u{a0}h"
        );
        assert_eq!(
            text(window(0, None, None, false), Unknown::NoMessage),
            NO_MESSAGE
        );
        assert_eq!(
            text(window(8_400_000, None, None, false), Unknown::Reset),
            "8.4M tokens · reset unknown"
        );
        assert_eq!(
            text(window(5, soon, None, true), Unknown::Reset),
            "reached · 5 tokens · resets in 2\u{a0}h"
        );
        assert_eq!(
            text(window(0, None, None, true), Unknown::NoMessage),
            "reached · 0 tokens"
        );
    }

    #[test]
    fn the_note_tells_where_a_share_comes_from_or_why_there_is_none() {
        let none = Limits::default();
        assert_eq!(about(&none), Some(ABOUT_DASH));
        let capped = Limits {
            five_hours: window(60, None, Some(100), false),
            week: Window::default(),
        };
        assert_eq!(about(&capped), Some(ABOUT_SHARE));
        let refused = Limits {
            five_hours: window(60, None, None, true),
            week: Window::default(),
        };
        assert_eq!(about(&refused), None, "a refusal needs no explaining");
    }

    #[test]
    fn a_told_window_says_its_reset_and_state_but_no_tokens() {
        let soon = Some(NOW as i64 + 2 * 3600);
        let told = |resets, reached| Window {
            used: 4_400_000,
            resets,
            reached,
            reported: Some(if reached { 100 } else { 35 }),
            ..Window::default()
        };
        let text = |w: Window, room| rest(&w, now(), Unknown::NoMessage, room);
        assert_eq!(text(told(soon, false), WIDE), "resets in 2\u{a0}h");
        assert_eq!(text(told(soon, false), 4), "2\u{a0}h");
        assert_eq!(text(told(soon, false), 2), "");
        assert_eq!(text(told(soon, true), WIDE), "reached · resets in 2\u{a0}h");
        assert_eq!(text(told(soon, true), 13), "reached · 2\u{a0}h");
        assert_eq!(text(told(soon, true), 8), "reached");
        assert_eq!(text(told(None, false), WIDE), RESET_UNKNOWN);
        let both = Limits {
            five_hours: told(soon, false),
            week: told(None, true),
        };
        assert_eq!(about(&both), Some(ABOUT_TOLD));
        let half = Limits {
            week: window(60, None, Some(100), false),
            ..both
        };
        assert_eq!(about(&half), Some(ABOUT_SHARE), "half told is an estimate");
    }

    #[test]
    fn the_section_is_its_heading_and_one_line_where_there_is_no_data_and_grows_with_its_note() {
        assert_eq!(height(None, 60, true), 3);
        assert_eq!(height(Some(&Limits::default()), 80, true), 5);
        assert_eq!(
            height(Some(&Limits::default()), 20, true),
            7,
            "the note wraps"
        );
        assert_eq!(
            height(Some(&Limits::default()), 20, false),
            4,
            "or is left out"
        );
    }
}
