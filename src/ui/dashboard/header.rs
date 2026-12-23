//! What the header says: envai and what is new with it at the left, the
//! folder the person is in and what starts there at the right.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::Seen;
use super::screen::Screen;
use super::tones::Role;
use super::view::tail;
use crate::core::fsutil::tilde;
use crate::core::release::Version;
use crate::core::utc::{moment, unix_seconds, written};

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// Both on one line. The folder gives way to the rest.
pub(super) fn draw(screen: &Screen, frame: &mut Frame, area: Rect) {
    let news = news(screen);
    let halves = [Constraint::Length(news.width() as u16), Constraint::Min(0)];
    let [left, right] = Layout::horizontal(halves).areas(area);
    frame.render_widget(Paragraph::new(news), left);
    let place = Paragraph::new(place(screen, right.width.into()));
    frame.render_widget(place.right_aligned(), right);
}

/// envai, its version, and what there is to look at.
pub(super) fn news(screen: &Screen) -> Line<'static> {
    let paint = &screen.look.paint;
    let mut said = vec![
        Span::raw(" "),
        "envai".fg(paint.role(Role::Bright)).bold(),
        format!(" {}", Version::of_envai()).fg(paint.label()),
    ];
    for (notice, role) in notices(screen.seen) {
        said.push(format!("  {notice}").fg(paint.role(role)));
    }
    Line::from(said)
}

/// What there is to look at, each with the colour it is said in.
pub(super) fn notices(seen: &Seen) -> Vec<(String, Role)> {
    let badge = super::rooms::badge(seen.rooms.rows.as_deref());
    [
        newer(seen).map(|said| (said, Role::Amber)),
        seen.quarantine.hint().map(|said| (said, Role::Red)),
        badge.map(|said| (said, Role::Red)),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// That there is a newer envai, or one that only waits for a restart.
pub(super) fn newer(seen: &Seen) -> Option<String> {
    match (&seen.installed, &seen.newer) {
        (Some(installed), _) => Some(format!("{installed} is installed")),
        (None, Some(newer)) => Some(format!("{newer} is out")),
        (None, None) => None,
    }
}

/// The profiles that start in the folder, each in its own colour.
pub(super) fn starting(screen: &Screen) -> Vec<Span<'static>> {
    let starts = screen.rows.here.starts.iter();
    let starts = starts.filter_map(|starts| {
        let mut profiles = screen.rows.profiles.iter();
        let n = profiles.position(|profile| profile.home == starts.profile)?;
        let name = screen.rows.profiles[n].name.clone();
        Some(name.fg(screen.look.paint.hue(n)).bold())
    });
    starts.collect()
}

/// ` uses work and codex`, after the folder; nothing where none starts in it.
pub(super) fn uses(screen: &Screen) -> Vec<Span<'static>> {
    let mut uses = Vec::new();
    for name in starting(screen) {
        let joint = if uses.is_empty() { " uses " } else { " and " };
        uses.extend([joint.fg(screen.look.paint.label()), name]);
    }
    uses
}

/// The end of the folder, which says more than its beginning.
pub(super) fn folder(screen: &Screen, width: usize) -> String {
    tail(&tilde(&screen.rows.here.dir, screen.home), width)
}

/// Seconds of the Unix time as the person's clock shows them; none until it is
/// known how far from the universal time that is.
fn here(seen: &Seen) -> Option<i64> {
    Some(unix_seconds(seen.now) + seen.utc_offset?)
}

/// `20:41` on the person's clock.
pub(super) fn time(seen: &Seen) -> Option<String> {
    let minutes = here(seen)?.div_euclid(60).rem_euclid(24 * 60);
    Some(format!("{:02}:{:02}", minutes / 60, minutes % 60))
}

/// `22 December, 20:41` on the person's clock.
pub(super) fn date_and_time(seen: &Seen) -> Option<String> {
    let here = moment(here(seen)?.try_into().ok()?)?;
    let written = written(here);
    let mut date = written.split(['-', 'T']).skip(1);
    let month: usize = date.next()?.parse().ok()?;
    let day: u8 = date.next()?.parse().ok()?;
    let month = MONTHS.get(month.checked_sub(1)?)?;
    Some(format!("{day} {month}, {}", time(seen)?))
}

/// The folder and the profiles that start in it, in `width`; the end of
/// the folder is what is kept of it.
pub(super) fn place(screen: &Screen, width: usize) -> Line<'static> {
    let paint = &screen.look.paint;
    let mut uses = uses(screen);
    uses.push(Span::raw(" "));
    let taken: usize = uses.iter().map(Span::width).sum();
    let room = width.saturating_sub(taken + 1);
    let dir = folder(screen, room);
    Line::from_iter(std::iter::once(dir.fg(paint.label())).chain(uses))
}

/// `said` at the left, the time at the right and the folder before it, for a
/// skin with a header of its own that has only one line for it.
pub(super) fn draw_after(said: Line, screen: &Screen, frame: &mut Frame, area: Rect) {
    let time = time(screen.seen).map(|time| format!(" {time} "));
    let time = Span::from(time.unwrap_or_default()).fg(screen.look.paint.label());
    let parts = [
        Constraint::Length(said.width() as u16),
        Constraint::Min(0),
        Constraint::Length(time.width() as u16),
    ];
    let [left, middle, right] = Layout::horizontal(parts).areas(area);
    frame.render_widget(said, left);
    let place = Paragraph::new(place(screen, middle.width.into()));
    frame.render_widget(place.right_aligned(), middle);
    frame.render_widget(time, right);
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::{date_and_time, notices, time};
    use crate::ui::dashboard::skin::drawn::board;
    use crate::ui::dashboard::tones::Role;
    use crate::ui::dashboard::{Depth, SKINS};

    #[test]
    fn the_time_is_the_person_s_and_goes_round_at_midnight() {
        let mut board = board("browse", SKINS[0], Depth::None);
        let mut at = |clock: u64, offset| {
            // Midnight of a day in 2026, universal time.
            let day = Duration::from_secs(1_790_985_600);
            board.seen.now = SystemTime::UNIX_EPOCH + day + Duration::from_secs(clock);
            board.seen.utc_offset = offset;
            time(&board.seen)
        };
        const HOUR: i64 = 3600;
        assert_eq!(at(20 * 3600 + 41 * 60 + 59, Some(0)).unwrap(), "20:41");
        assert_eq!(at(9 * 3600, Some(3 * HOUR)).unwrap(), "12:00");
        assert_eq!(at(23 * 3600, Some(2 * HOUR)).unwrap(), "01:00");
        assert_eq!(at(3600, Some(-5 * HOUR)).unwrap(), "20:00");
        assert_eq!(at(0, Some(5 * HOUR + 1800)).unwrap(), "05:30");
        assert_eq!(at(0, None), None, "not known yet");
    }

    #[test]
    fn the_date_is_that_of_the_person_s_day() {
        let mut board = board("browse", SKINS[0], Depth::None);
        let mut at = |unix: u64, offset| {
            board.seen.now = SystemTime::UNIX_EPOCH + Duration::from_secs(unix);
            board.seen.utc_offset = offset;
            date_and_time(&board.seen)
        };
        const HOUR: i64 = 3600;
        const YEAR: u64 = 1_798_761_600; // 1 January 2027
        assert_eq!(at(YEAR, Some(0)).unwrap(), "1 January, 00:00");
        assert_eq!(at(YEAR, Some(-HOUR)).unwrap(), "31 December, 23:00");
        assert_eq!(at(YEAR - 1, Some(2 * HOUR)).unwrap(), "1 January, 01:59");
        assert_eq!(at(YEAR, None), None, "not known yet");
        assert_eq!(at(0, Some(-HOUR)), None, "before there is a date");
        assert_eq!(at(1 << 40, Some(0)), None, "a clock gone wrong");
    }

    #[test]
    fn what_is_new_with_envai_is_amber_and_what_was_moved_red() {
        let of = |name| {
            let board = board(name, SKINS[0], Depth::None);
            notices(&board.seen)
        };
        assert!(of("browse").is_empty());
        let news = of("news");
        assert_eq!(news[0], ("9.8.7 is out".into(), Role::Amber));
        assert_eq!((news.len(), news[1].1), (2, Role::Red));
        assert_eq!(of("restart"), [("9.8.7 is installed".into(), Role::Amber)]);
        let rooms = of("at-work");
        assert_eq!(rooms.len(), 1);
        assert_eq!(rooms[0].1, Role::Red);
    }
}
