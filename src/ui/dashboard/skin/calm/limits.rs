//! The windows of a profile with the clock's mark in each gauge: a cell where
//! the time that has passed ends, and under the gauge whether the limit is
//! used slower or faster than that.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::Line;

use crate::ui::dashboard::level::{self, Level};
use crate::ui::dashboard::limit_rows::{LimitRow, LimitRows};
use crate::ui::dashboard::paint::Paint;
use crate::ui::dashboard::skin::Look;
use crate::ui::dashboard::skin::shapes::{after, spot};
use crate::ui::dashboard::tones::Role;

/// Where the time that has passed ends.
const MARK: &str = "█";
const MARK_MEANS: &str = " how much of the time has passed";
/// The least a name takes with the air after it.
const NAME: u16 = 10;
const AFTER_NAME: u16 = 2;
const GAUGE: u16 = 42;
/// Smaller, it says nothing the share does not.
const LEAST_GAUGE: u16 = 6;
/// The share with the air before it, and the air after it.
const SHARE: u16 = 6;
const AFTER_SHARE: u16 = 3;
/// `resets in 6 d 16 h`, kept beside the gauge before it grows.
const REST: u16 = 18;

pub(super) struct BesideTheClock;

impl LimitRows for BesideTheClock {
    fn height(&self, rows: &[LimitRow], room: bool) -> u16 {
        rows.iter().map(|row| lines_of(row, room)).sum()
    }

    fn draw(&self, rows: &[LimitRow], room: bool, look: &Look, frame: &mut Frame, area: Rect) {
        let mut y = 0;
        for row in rows {
            let gauge = draw_row(row, look, frame, spot(area, 0, y));
            if let (Some(pace), true) = (row.pace, room) {
                let said = pace.speed.said().fg(pace.speed.colour(&look.paint));
                frame.render_widget(said, spot(area, gauge, y + 1));
            }
            y += lines_of(row, room);
        }
    }

    fn legend(&self, rows: &[LimitRow], paint: &Paint) -> Option<Line<'static>> {
        rows.iter().find_map(|row| row.pace)?;
        Some(Line::from(vec![
            MARK.fg(paint.role(Role::Bright)),
            MARK_MEANS.fg(paint.label()),
        ]))
    }

    /// That of its gauges.
    fn name_colour(&self, hue: Color, _: &Paint) -> Color {
        hue
    }
}

/// With what is said of the clock and the air under it.
fn lines_of(row: &LimitRow, room: bool) -> u16 {
    match (room, row.pace) {
        (false, _) => 1,
        (true, None) => 2,
        (true, Some(_)) => 3,
    }
}

/// The columns its gauge begins on and how wide it is, in a row so wide; none
/// where a gauge has no room.
fn gauge_of(name: u16, width: u16) -> Option<(u16, u16)> {
    let at = NAME.max(name.saturating_add(AFTER_NAME));
    let room = width.checked_sub(at.saturating_add(SHARE))?;
    let beside_rest = room.saturating_sub(AFTER_SHARE + REST);
    let gauge = beside_rest.max(room.min(LEAST_GAUGE)).min(GAUGE);
    (gauge >= LEAST_GAUGE).then_some((at, gauge))
}

/// Where its gauge begins.
fn draw_row(row: &LimitRow, look: &Look, frame: &mut Frame, area: Rect) -> u16 {
    let paint = &look.paint;
    let Some((at, width)) = gauge_of(row.name.chars().count() as u16, area.width) else {
        frame.render_widget(Line::raw(row.in_brief()), area);
        return 0;
    };
    let level = Level::of(row.share);
    let text = paint.role(Role::Text);
    frame.render_widget(row.name.clone().fg(text), area);
    let colour = level.colour_from(row.hue, paint);
    let gauge = look
        .skin
        .ornament
        .gauge(row.share.unwrap_or(0), width.into(), colour, paint);
    frame.render_widget(gauge, after(area, at));
    if let Some(pace) = row.pace {
        let mark = MARK.fg(paint.role(Role::Bright));
        frame.render_widget(mark, after(area, at + marked(pace.passed, width)));
    }
    let share = level::said(row.share).fg(level.of_number(paint)).bold();
    let place = Rect {
        width: SHARE,
        ..after(area, at + width)
    };
    frame.render_widget(Line::from(share).right_aligned(), place);
    let place = after(area, at + width + SHARE + AFTER_SHARE);
    frame.render_widget(row.rest(place.width.into()).fg(text), place);
    at
}

/// The cell of a gauge `width` wide that the time has come to.
fn marked(passed: u8, width: u16) -> u16 {
    let cell = (u32::from(width) * u32::from(passed) + 50) / 100;
    (cell as u16).min(width.saturating_sub(1))
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use ratatui::Terminal;
    use ratatui::backend::TestBackend;
    use ratatui::style::Color;

    use super::*;
    use crate::core::usage::Reported;
    use crate::ui::dashboard::limit_rows;
    use crate::ui::dashboard::limits_display::Display;
    use crate::ui::dashboard::skin::drawn::rows;
    use crate::ui::dashboard::{Depth, SKINS};

    /// Two windows of five hours, half over, only the second with a known
    /// length: their height, and what each line begins with.
    fn drawn(room: bool) -> (u16, Vec<String>) {
        const NOW: u64 = 1_796_000_000;
        let window = |minutes| Reported {
            name: "window".into(),
            group: None,
            percent: 20.0,
            minutes,
            resets: Some(NOW + 150 * 60),
        };
        let windows = [window(None), window(Some(300))];
        let limits = Display::Reported(windows.iter().collect(), String::new());
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW);
        let of = limit_rows::of(&limits, now, Color::Reset);
        let look = Look::new(SKINS, &super::super::SKIN, Depth::None);
        let mut terminal = Terminal::new(TestBackend::new(86, 6)).unwrap();
        let shown = terminal.draw(|frame| {
            BesideTheClock.draw(&of, room, &look, frame, frame.area());
        });
        let shown = rows(shown.unwrap().buffer);
        let first = |row: &String| row.split_whitespace().next().unwrap_or("").to_owned();
        let height = BesideTheClock.height(&of, room);
        (height, shown.iter().map(first).collect())
    }

    #[test]
    fn a_row_has_its_words_and_air_only_with_room_and_only_beside_a_clock() {
        assert_eq!(
            drawn(true),
            (
                5,
                ["unknown", "", "5", "slower", "", ""]
                    .map(Into::into)
                    .into()
            )
        );
        assert_eq!(
            drawn(false),
            (2, ["unknown", "5", "", "", "", ""].map(Into::into).into())
        );
    }

    #[test]
    fn the_mark_stands_where_the_time_ends_and_in_the_gauge() {
        let at = |passed| marked(passed, 42);
        assert_eq!([0, 5, 59, 99, 100].map(at), [0, 2, 25, 41, 41]);
        assert_eq!((marked(100, 1), marked(100, 0)), (0, 0));
    }

    #[test]
    fn a_gauge_gives_way_to_the_reset_and_then_goes() {
        assert_eq!(gauge_of(4, 86), Some((10, 42)));
        assert_eq!(gauge_of(4, 79), Some((10, 42)), "to the cell");
        assert_eq!(gauge_of(4, 78), Some((10, 41)));
        assert_eq!(gauge_of(4, 43), Some((10, 6)));
        assert_eq!(gauge_of(4, 22), Some((10, 6)), "the reset has no room");
        assert_eq!(gauge_of(4, 21), None);
        assert_eq!(gauge_of(4, 9), None);
        assert_eq!(gauge_of(11, 86), Some((13, 42)), "a longer name");
        assert_eq!(gauge_of(8, 86), Some((10, 42)));
        assert_eq!(gauge_of(9, 86), Some((11, 42)));
        assert_eq!(gauge_of(u16::MAX, 86), None);
    }
}
