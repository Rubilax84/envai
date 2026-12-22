//! The selected profile's windows, their shares and when they reset.

use std::time::{Duration, SystemTime};

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::Span;
use ratatui::widgets::{Paragraph, Wrap};

use super::level::{self, Level};
use super::limits_display::{Display, length};
use super::skin::{Heading, Look};
use super::tones::Role;
use crate::core::limits::Window;
use crate::core::text::printable;
use crate::core::usage::Reported;
use crate::ui::ago;
use crate::ui::limits::{resets_in, tokens};

const LIMITS: &str = "limits";
const NAME: u16 = 5;
const SHARE: u16 = 5;
const GAUGE: u16 = 22;
const GAP: u16 = 2;
const NO_MESSAGE: &str = "no message in it";
const RESET_UNKNOWN: &str = "reset unknown";
const UNTOUCHED: &str = "not used yet";
const REACHED: &str = "reached";

/// With the heading over them.
pub(super) fn height(limits: &Display, width: u16, with_note: bool, look: &Look) -> u16 {
    look.skin.ornament.heading_height() + body_height(limits, width, with_note)
}

/// The windows and the note under them.
pub(super) fn body_height(limits: &Display, width: u16, with_note: bool) -> u16 {
    let note = limits.note(with_note).map_or(0, |note| {
        Paragraph::new(note)
            .wrap(Wrap { trim: true })
            .line_count(width) as u16
    });
    limits.rows() + note
}

pub(super) fn draw(
    frame: &mut Frame,
    area: Rect,
    limits: &Display,
    now: SystemTime,
    with_note: bool,
    look: &Look,
) {
    let (ornament, paint) = (look.skin.ornament, &look.paint);
    let parts = [
        Constraint::Length(ornament.heading_height()),
        Constraint::Fill(1),
    ];
    let [head, body] = Layout::vertical(parts).areas(area);
    let heading = ornament.heading(Heading::Title(LIMITS), head.width, paint);
    frame.render_widget(Paragraph::new(heading), head);
    draw_body(frame, body, limits, now, with_note, look);
}

/// The same under a heading of the caller's own.
pub(super) fn draw_body(
    frame: &mut Frame,
    area: Rect,
    limits: &Display,
    now: SystemTime,
    with_note: bool,
    look: &Look,
) {
    let label = Style::new().fg(look.paint.role(Role::Label));
    let parts = [Constraint::Length(limits.rows()), Constraint::Fill(1)];
    let [body, foot] = Layout::vertical(parts).areas(area);
    let mut rows = body.rows();
    match limits {
        Display::Empty(text) => {
            frame.render_widget(Paragraph::new(text.as_str()).style(label), body)
        }
        Display::Claude(l) => {
            for ((name, w, unknown), row) in [
                ("5 h", &l.five_hours, Unknown::NoMessage),
                ("week", &l.week, Unknown::Reset),
            ]
            .into_iter()
            .zip(rows)
            {
                window_row(frame, row, name, w.percent(), look, |room| {
                    rest(w, now, unknown, room)
                });
            }
        }
        Display::Reported(windows, _) => {
            let names: Vec<_> = windows.iter().map(|w| named(w)).collect();
            let widest = names.iter().map(|n| n.chars().count()).max().unwrap_or(0);
            for ((w, name), row) in windows.iter().zip(names).zip(&mut rows) {
                let name = format!("{name:widest$}");
                window_row(frame, row, &name, Some(w.share()), look, |room| {
                    reset(w, now, room)
                });
            }
        }
    }
    if let Some(note) = limits.note(with_note) {
        frame.render_widget(
            Paragraph::new(note).style(label).wrap(Wrap { trim: true }),
            foot,
        );
    }
}

/// `Gemini 5 h`, or `5 h` where the agent has limits of one kind.
fn named(window: &Reported) -> String {
    let length = length(window).unwrap_or_else(|| "unknown".into());
    match &window.group {
        Some(group) => format!("{} {length}", printable(group)),
        None => length,
    }
}

/// When a window the agent itself told resets, cut as `rest` cuts.
fn reset(window: &Reported, now: SystemTime, room: usize) -> String {
    if window.is_untouched() {
        return fitting([UNTOUCHED.to_owned()], room);
    }
    let at = window
        .resets
        .and_then(|t| SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(t)));
    let Some(at) = at else {
        return fitting([RESET_UNKNOWN.to_owned()], room);
    };
    let left = ago::since(now, at);
    fitting([format!("{RESETS_IN}{left}"), left], room)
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
    percent: Option<u8>,
    look: &Look,
    detail: impl FnOnce(usize) -> String,
) {
    let name_width = NAME.max(name.chars().count() as u16);
    if area.width < name_width + SHARE + 3 * GAP + 4 {
        frame.render_widget(
            Paragraph::new(format!("{} {name}", level::said(percent))),
            area,
        );
        return;
    }
    let paint = &look.paint;
    let level = Level::of(percent);
    let parts = [
        Constraint::Length(name_width),
        Constraint::Max(GAUGE),
        Constraint::Length(SHARE),
        Constraint::Fill(1),
    ];
    let [name_area, gauge_area, share_area, rest_area] =
        Layout::horizontal(parts).spacing(GAP).areas(area);
    let label = Style::new().fg(paint.role(Role::Label));
    frame.render_widget(Paragraph::new(name.to_owned()).style(label), name_area);
    let (share, wide) = (percent.unwrap_or(0), gauge_area.width.into());
    let ornament = look.skin.ornament;
    let gauge = ornament.gauge(share, wide, level.colour(paint), paint);
    frame.render_widget(gauge, gauge_area);
    let share = Span::raw(level::said(percent))
        .fg(level.colour(paint))
        .bold();
    frame.render_widget(Paragraph::new(share).right_aligned(), share_area);
    let said = detail(rest_area.width.into());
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
    use crate::core::limits::Limits;
    use std::time::Duration;

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::ui::dashboard::{Depth, SKINS};

    const NOW: u64 = 1_796_000_000;

    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(NOW)
    }

    fn look() -> Look {
        Look::new(SKINS, SKINS[0], Depth::None)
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
    fn a_window_told_past_full_is_drawn_full() {
        let window = Reported {
            name: "window".into(),
            group: None,
            percent: 150.0,
            minutes: Some(300),
            resets: None,
        };
        let limits = Display::Reported(vec![&window], String::new());
        let look = look();
        let mut terminal = Terminal::new(TestBackend::new(60, 4)).unwrap();
        let drawn = terminal.draw(|frame| {
            draw(frame, frame.area(), &limits, now(), false, &look);
        });
        let buffer = drawn.unwrap().buffer;
        let row: String = (0..60).map(|x| buffer[(x, 2)].symbol()).collect();
        assert!(row.contains("━ "), "{row}");
        assert!(row.contains("100%") && !row.contains('─'), "{row}");
    }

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
    }

    #[test]
    fn the_section_is_its_heading_and_one_line_where_there_is_no_data_and_grows_with_its_note() {
        assert_eq!(height(&Display::Empty("none".into()), 60, true, &look()), 3);
        assert_eq!(
            height(&Display::Claude(&Limits::default()), 80, true, &look()),
            5
        );
        assert_eq!(
            height(&Display::Claude(&Limits::default()), 20, true, &look()),
            7,
            "the note wraps"
        );
        assert_eq!(
            height(&Display::Claude(&Limits::default()), 20, false, &look()),
            4,
            "or is left out"
        );
    }
}
