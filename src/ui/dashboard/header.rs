//! What the header says: envai and what is new with it at the left, the
//! folder the person is in and what starts there at the right.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::screen::Screen;
use super::tones::Role;
use super::view::tail;
use crate::core::fsutil::tilde;
use crate::core::release::Version;
use crate::core::utc::unix_seconds;

impl Screen<'_> {
    /// Both on one line. The folder gives way to the rest.
    pub(super) fn draw_headline(&self, frame: &mut Frame, area: Rect) {
        let news = self.news();
        let halves = [Constraint::Length(news.width() as u16), Constraint::Min(0)];
        let [left, right] = Layout::horizontal(halves).areas(area);
        frame.render_widget(Paragraph::new(news), left);
        let place = Paragraph::new(self.place(right.width.into()));
        frame.render_widget(place.right_aligned(), right);
    }

    /// envai, its version, and what there is to look at.
    pub(super) fn news(&self) -> Line<'static> {
        let paint = &self.look.paint;
        let mut said = vec![
            Span::raw(" "),
            "envai".fg(paint.role(Role::Bright)).bold(),
            format!(" {}", Version::of_envai()).fg(paint.label()),
        ];
        for (notice, role) in self.notices() {
            said.push(format!("  {notice}").fg(paint.role(role)));
        }
        Line::from(said)
    }

    /// What there is to look at, each with the colour it is said in.
    pub(super) fn notices(&self) -> Vec<(String, Role)> {
        let newer = match (&self.seen.installed, &self.seen.newer) {
            (Some(installed), _) => Some(format!("{installed} is installed")),
            (None, Some(newer)) => Some(format!("{newer} is out")),
            (None, None) => None,
        };
        let badge = super::rooms::badge(self.seen.rooms.rows.as_deref());
        [
            newer.map(|said| (said, Role::Amber)),
            self.seen.quarantine.hint().map(|said| (said, Role::Red)),
            badge.map(|said| (said, Role::Red)),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    /// The profiles that start in the folder, each in its own colour.
    pub(super) fn starting(&self) -> Vec<Span<'static>> {
        let starts = self.rows.here.starts.iter();
        let starts = starts.filter_map(|starts| {
            let mut profiles = self.rows.profiles.iter();
            let n = profiles.position(|profile| profile.home == starts.profile)?;
            let name = self.rows.profiles[n].name.clone();
            Some(name.fg(self.look.paint.hue(n)).bold())
        });
        starts.collect()
    }

    /// The end of the folder, which says more than its beginning.
    pub(super) fn folder(&self, width: usize) -> String {
        tail(&tilde(&self.rows.here.dir, self.home), width)
    }

    /// `20:41` on the person's clock; none until it is known how far from the
    /// universal time that is.
    pub(super) fn time(&self) -> Option<String> {
        let here = unix_seconds(self.seen.now) + self.seen.utc_offset?;
        let minutes = here.div_euclid(60).rem_euclid(24 * 60);
        Some(format!("{:02}:{:02}", minutes / 60, minutes % 60))
    }

    /// The folder and the profiles that start in it, in `width`; the end of
    /// the folder is what is kept of it.
    pub(super) fn place(&self, width: usize) -> Line<'static> {
        let paint = &self.look.paint;
        let mut uses = Vec::new();
        for name in self.starting() {
            let joint = if uses.is_empty() { " uses " } else { " and " };
            uses.extend([joint.fg(paint.label()), name]);
        }
        uses.push(Span::raw(" "));
        let taken: usize = uses.iter().map(Span::width).sum();
        let room = width.saturating_sub(taken + 1);
        let dir = self.folder(room);
        Line::from_iter(std::iter::once(dir.fg(paint.label())).chain(uses))
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use super::Screen;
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
            Screen::of(&board).time()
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
    fn what_is_new_with_envai_is_amber_and_what_was_moved_red() {
        let of = |name| {
            let board = board(name, SKINS[0], Depth::None);
            Screen::of(&board).notices()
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
