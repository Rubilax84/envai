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
use crate::core::limits::{Limits, Window};
use crate::ui::limits::{resets_in, tokens};

const NAME: u16 = 5;
const SHARE: u16 = 5;
const GAUGE: u16 = 22;
const GAP: u16 = 2;
const LINE: &str = "━";
/// What a share of a window is a share of; said where one is.
const ABOUT_SHARE: &str = "an estimate from the last time the account was refused";
/// Said where no window was ever refused, so no share is known.
const ABOUT_DASH: &str = "— no refusal seen yet, so the share is not known";
const NO_DATA: &str = "no limit data for this agent";
const NO_MESSAGE: &str = "no message in it";
const RESET_UNKNOWN: &str = "reset unknown";
const REACHED: &str = "reached";

/// The sentence under the gauges, where one is needed.
pub(super) fn about(limits: &Limits) -> Option<&'static str> {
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
pub(super) fn height(limits: Option<&Limits>, width: u16) -> u16 {
    let Some(limits) = limits else { return 2 };
    let note = about(limits).map_or(0, |note| {
        Paragraph::new(note)
            .wrap(Wrap { trim: true })
            .line_count(width) as u16
    });
    3 + note
}

pub(super) fn draw(frame: &mut Frame, area: Rect, limits: Option<&Limits>, now: SystemTime) {
    let label = Style::new().fg(role(Role::Label));
    let Some(limits) = limits else {
        let rows = Layout::vertical([Constraint::Length(1), Constraint::Length(1)]).split(area);
        frame.render_widget(Paragraph::new("limits").style(label), rows[0]);
        frame.render_widget(Paragraph::new(NO_DATA).style(label), rows[1]);
        return;
    };
    let note = about(limits).unwrap_or_default();
    let note_height = height(Some(limits), area.width).saturating_sub(3);
    let parts = [
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(note_height),
    ];
    let rows = Layout::vertical(parts).split(area);
    frame.render_widget(Paragraph::new("limits").style(label), rows[0]);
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
        .filled_symbol(LINE)
        .unfilled_symbol(LINE)
        .filled_style(Style::new().fg(level.colour()))
        .unfilled_style(Style::new().fg(role(Role::Track)))
        .label(Line::raw(""))
        .ratio(f64::from(percent.unwrap_or(0)) / 100.0);
    frame.render_widget(gauge, gauge_area);
    let share = Span::raw(level::said(percent)).fg(level.colour()).bold();
    frame.render_widget(Paragraph::new(share).right_aligned(), share_area);
    let said = Paragraph::new(rest(window, now, unknown)).style(label);
    frame.render_widget(said, rest_area);
}

/// `1.2M tokens · resets in 2 h`.
fn rest(window: &Window, now: SystemTime, unknown: Unknown) -> String {
    let resets = resets_in(window, now);
    let used = match (window.used, unknown) {
        (0, Unknown::NoMessage) if resets.is_none() && !window.reached => return NO_MESSAGE.into(),
        _ => tokens(window.used),
    };
    let ends = resets.unwrap_or_else(|| match unknown {
        Unknown::NoMessage => String::new(),
        Unknown::Reset => RESET_UNKNOWN.into(),
    });
    let state = match window.reached {
        true => format!("{REACHED} · "),
        false => String::new(),
    };
    match ends.is_empty() {
        true => format!("{state}{used}"),
        false => format!("{state}{used} · {ends}"),
    }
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
        }
    }

    #[test]
    fn a_window_says_its_tokens_and_its_reset_or_that_it_has_none() {
        let soon = Some(NOW as i64 + 2 * 3600);
        let text = |w: Window, unknown| rest(&w, now(), unknown);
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
    fn the_section_is_two_lines_where_there_is_no_data_and_grows_with_its_note() {
        assert_eq!(height(None, 60), 2);
        assert_eq!(height(Some(&Limits::default()), 80), 4);
        assert_eq!(height(Some(&Limits::default()), 20), 6, "the note wraps");
    }
}
