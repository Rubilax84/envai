//! The windows of one profile as rows: what each says of itself, and how a
//! skin draws them.

use std::time::{Duration, SystemTime};

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::level::{self, Level};
use super::limits_display::{Display, FIVE_HOURS, WEEK, length};
use super::pace::{Pace, Speed};
use super::paint::Paint;
use super::skin::Look;
use super::tones::Role;
use crate::core::limits::Window;
use crate::core::text::printable;
use crate::core::usage::Reported;
use crate::ui::ago;
use crate::ui::limits::{resets_in, tokens};

const NAME: u16 = 5;
const SHARE: u16 = 5;
const GAUGE: u16 = 22;
const GAP: u16 = 2;
const NO_MESSAGE: &str = "no message in it";
const RESET_UNKNOWN: &str = "reset unknown";
const UNTOUCHED: &str = "not used yet";
const REACHED: &str = "reached";
const FASTER: &str = " · faster than the clock";
const FASTER_IN_SHORT: &str = " · faster";

/// How a skin draws the rows, and what more than a line it says in each.
pub(super) trait LimitRows: Sync {
    /// The lines they take: one each, or with all this skin has to say where
    /// there is `room` for that.
    fn height(&self, rows: &[LimitRow], _room: bool) -> u16 {
        rows.len() as u16
    }

    fn draw(&self, rows: &[LimitRow], room: bool, look: &Look, frame: &mut Frame, area: Rect);

    /// What a sign of its own in these rows means.
    fn legend(&self, _rows: &[LimitRow], _paint: &Paint) -> Option<Line<'static>> {
        None
    }

    /// The colour of the profile's name over them, on the page of all.
    fn name_colour(&self, _hue: Color, paint: &Paint) -> Color {
        paint.accent()
    }
}

/// One window: which one, how full, how that is beside the clock.
pub(super) struct LimitRow<'a> {
    /// `5 h`, `Gemini week`: as wide as the widest of them.
    pub name: String,
    /// How long the window is, where that is told.
    pub minutes: Option<u64>,
    pub share: Option<u8>,
    pub pace: Option<Pace>,
    /// Whether a line of it says that it is used faster than the clock.
    pub warns: bool,
    /// Its profile's own colour.
    pub hue: Color,
    window: Source<'a>,
    now: SystemTime,
}

enum Source<'a> {
    Claude(&'a Window, Unknown),
    Reported(&'a Reported),
}

impl LimitRow<'_> {
    /// When it resets and what is counted in it, as much as `room` holds.
    pub(super) fn rest(&self, room: usize) -> String {
        match self.window {
            Source::Claude(window, unknown) => rest(window, self.now, unknown, room),
            Source::Reported(window) => reset(window, self.now, room),
        }
    }

    /// Said after `taken` cells of `room`, whole or not at all: how it stands
    /// beside the clock, where that is worth a word.
    fn hurry(&self, taken: usize, room: usize) -> Option<&'static str> {
        let speed = self.pace.filter(|_| self.warns)?.speed;
        let long = match speed {
            Speed::Faster => FASTER,
            Speed::InStep | Speed::Slower => return None,
        };
        let left = room.saturating_sub(taken);
        let forms = [long, FASTER_IN_SHORT].into_iter();
        forms.into_iter().find(|said| said.chars().count() <= left)
    }

    /// The models it is a limit of, where the agent has a limit to each group.
    pub(super) fn group(&self) -> Option<String> {
        match self.window {
            Source::Claude(..) => None,
            Source::Reported(window) => window.group.as_deref().map(printable),
        }
    }

    /// `35% week`, where there is no room for a gauge.
    pub(super) fn in_brief(&self) -> String {
        format!("{} {}", level::said(self.share), self.name)
    }
}

/// None where there is no data to have a row of.
pub(super) fn of<'a>(limits: &'a Display, now: SystemTime, hue: Color) -> Vec<LimitRow<'a>> {
    let mut rows: Vec<_> = match limits {
        Display::Empty(_) => Vec::new(),
        Display::Claude(told) => [
            ("5 h", FIVE_HOURS, &told.five_hours, Unknown::NoMessage),
            ("week", WEEK, &told.week, Unknown::Reset),
        ]
        .map(|(name, minutes, window, unknown)| {
            let share = window.percent();
            let resets = window.resets.and_then(|at| at.try_into().ok());
            LimitRow {
                name: name.into(),
                minutes: Some(minutes),
                share,
                pace: Pace::of(share, Some(minutes), resets, now),
                warns: false,
                hue,
                window: Source::Claude(window, unknown),
                now,
            }
        })
        .into(),
        Display::Reported(windows, _) => windows
            .iter()
            .map(|window| LimitRow {
                name: named(window),
                minutes: window.minutes,
                share: Some(window.share()),
                pace: Pace::of(Some(window.share()), window.minutes, window.resets, now),
                warns: false,
                hue,
                window: Source::Reported(window),
                now,
            })
            .collect(),
    };
    let widest = rows.iter().map(|row| row.name.chars().count()).max();
    let widest = widest.unwrap_or(0);
    for row in &mut rows {
        row.name = format!("{:widest$}", row.name);
    }
    rows
}

/// A line to each: its name, a short gauge, the share in its level's colour.
pub(super) struct InALine;

impl LimitRows for InALine {
    fn draw(&self, rows: &[LimitRow], _: bool, look: &Look, frame: &mut Frame, area: Rect) {
        for (row, place) in rows.iter().zip(area.rows()) {
            let colour = Level::of(row.share).colour(&look.paint);
            draw_in_a_line(row, (colour, colour), look, frame, place);
        }
    }
}

/// The gauge in the first of the two colours, the number in the second.
pub(super) fn draw_in_a_line(
    row: &LimitRow,
    (of_gauge, of_number): (Color, Color),
    look: &Look,
    frame: &mut Frame,
    area: Rect,
) {
    let name_width = NAME.max(row.name.chars().count() as u16);
    if area.width < name_width.saturating_add(SHARE + 3 * GAP + 4) {
        return frame.render_widget(Paragraph::new(row.in_brief()), area);
    }
    let paint = &look.paint;
    let parts = [
        Constraint::Length(name_width),
        Constraint::Max(GAUGE),
        Constraint::Length(SHARE),
        Constraint::Fill(1),
    ];
    let [name_area, gauge_area, share_area, rest_area] =
        Layout::horizontal(parts).spacing(GAP).areas(area);
    let label = Style::new().fg(paint.role(Role::Label));
    frame.render_widget(Paragraph::new(row.name.clone()).style(label), name_area);
    let (share, wide) = (row.share.unwrap_or(0), gauge_area.width.into());
    let ornament = look.skin.ornament;
    let gauge = ornament.gauge(share, wide, of_gauge, paint);
    frame.render_widget(gauge, gauge_area);
    let share = Span::raw(level::said(row.share)).fg(of_number).bold();
    frame.render_widget(Paragraph::new(share).right_aligned(), share_area);
    let said = row.rest(rest_area.width.into());
    let hurry = row.hurry(said.chars().count(), rest_area.width.into());
    let mut said = Line::from(said);
    said.extend(hurry.map(|hurry| hurry.fg(Speed::Faster.colour(paint))));
    frame.render_widget(Paragraph::new(said).style(label), rest_area);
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
    use ratatui::Terminal;
    use ratatui::backend::TestBackend;

    use super::*;
    use crate::core::limits::Limits;
    use crate::ui::dashboard::{Depth, SKINS};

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
    fn a_row_in_a_line_with_no_room_for_a_gauge_says_only_its_share() {
        let told = Limits {
            five_hours: window(40, None, Some(100), false),
            week: window(5, None, Some(100), false),
            observed: None,
        };
        let limits = Display::Claude(&told);
        let mut rows = of(&limits, now(), Color::Red);
        let look = Look::new(SKINS, SKINS[0], Depth::None);
        let drawn = |rows: &[LimitRow], width: u16| {
            let mut terminal = Terminal::new(TestBackend::new(width, 2)).unwrap();
            let area = Rect::new(0, 0, width, 2);
            let drawn = terminal.draw(|frame| InALine.draw(rows, true, &look, frame, area));
            let drawn = drawn.unwrap().buffer.content.chunks(width.into());
            let lines = drawn.map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>());
            lines.map(|row| row.trim().to_owned()).collect::<Vec<_>>()
        };
        assert_eq!(drawn(&rows, 19), ["40% 5 h", "5% week"]);
        assert!(drawn(&rows, 20)[0].starts_with("5 h"));
        rows[0].name = "x".repeat(u16::MAX.into());
        assert!(drawn(&rows, 90)[0].starts_with("40% xx"), "of any length");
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
    fn each_window_is_a_row_beside_the_clock_where_its_length_and_reset_are_known() {
        let paces = |limits: &Display| -> Vec<_> {
            let rows = of(limits, now(), Color::Red);
            let passed = |row: &LimitRow| (row.name.clone(), row.pace.map(|pace| pace.passed));
            rows.iter().map(passed).collect()
        };
        let resets_in = |hours: i64| {
            let resets = NOW as i64 + hours * 60 * 60;
            window(5, Some(resets), Some(100), false)
        };
        let mut told = Limits {
            five_hours: resets_in(1),
            week: resets_in(3 * 24),
            observed: None,
        };
        let rows = paces(&Display::Claude(&told));
        assert_eq!(rows, [("5 h ".into(), Some(80)), ("week".into(), Some(57))]);
        told.five_hours.resets = Some(-5);
        told.week.resets = None;
        let rows = paces(&Display::Claude(&told));
        assert_eq!(rows, [("5 h ".into(), None), ("week".into(), None)]);

        let window = |minutes, resets| Reported {
            name: "window".into(),
            group: None,
            percent: 40.0,
            minutes,
            resets,
        };
        let soon = Some(NOW + 60 * 60);
        let windows = [window(Some(300), soon), window(None, soon)];
        let rows = paces(&Display::Reported(windows.iter().collect(), String::new()));
        assert_eq!(
            rows.iter().map(|row| row.1).collect::<Vec<_>>(),
            [Some(80), None]
        );
        assert!(
            rows.iter().all(|row| row.0.len() == rows[0].0.len()),
            "{rows:?}"
        );
        assert!(paces(&Display::Empty("none".into())).is_empty());
    }

    #[test]
    fn a_row_tells_its_length_and_the_models_it_is_a_limit_of() {
        let of = |limits: &Display| -> Vec<_> {
            let rows = of(limits, now(), Color::Red);
            rows.iter().map(|row| (row.minutes, row.group())).collect()
        };
        let told = Limits::default();
        let both = [(Some(FIVE_HOURS), None), (Some(WEEK), None)];
        assert_eq!(of(&Display::Claude(&told)), both);
        let window = |group: Option<&str>, minutes| Reported {
            name: "window".into(),
            group: group.map(Into::into),
            percent: 40.0,
            minutes,
            resets: None,
        };
        let windows = [window(Some("Ge\u{1b}mini"), Some(90)), window(None, None)];
        let told = Display::Reported(windows.iter().collect(), String::new());
        assert_eq!(
            of(&told),
            [(Some(90), Some("Ge\u{fffd}mini".into())), (None, None)]
        );
    }
}
