//! What a screen too low for all of the list says of it: how many are out of
//! sight, how many of those are used up, and the selected one's tightest
//! limit.

use std::ops::Range;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::Stylize;
use ratatui::text::Line;

use super::level::Level;
use super::limits_display::{Headline, display};
use super::screen::Screen;
use crate::core::profile::Profile;

/// A limit used up.
const FULL: u8 = 100;

impl Screen<'_> {
    /// In one line, in place of the list. The limit is what is kept where
    /// both do not fit.
    pub(super) fn draw_glimpse(&self, frame: &mut Frame, area: Rect) {
        let selected = self.rows.selected;
        let others = self.out_of_sight(selected..selected + 1);
        let limit = self.rows.current().map(|profile| self.limit(profile));
        let limit = limit.filter(|limit| limit.percent.is_some());
        let limit = limit.map_or_else(Line::default, |limit| {
            let colour = Level::of(limit.percent).colour(&self.look.paint);
            Line::from(format!("{} ", limit.said(true)).fg(colour))
        });
        let parts = [Constraint::Min(0), Constraint::Length(limit.width() as u16)];
        let [left, right] = Layout::horizontal(parts).areas(area);
        frame.render_widget(others, left);
        frame.render_widget(limit, right);
    }

    /// ` +3 others, 1 full`: the entries but for those in `shown`, and how
    /// many of them have a limit used up. Empty where none is out of sight.
    pub(super) fn out_of_sight(&self, shown: Range<usize>) -> Line<'static> {
        let hidden = |n: &usize| !shown.contains(n);
        let count = (0..self.rows.count()).filter(hidden).count();
        let paint = &self.look.paint;
        let said = match count {
            0 => return Line::default(),
            1 => " +1 other".to_owned(),
            count => format!(" +{count} others"),
        };
        let profiles = self.rows.profiles.iter().enumerate();
        let is_full = |profile: &Profile| self.limit(profile).percent >= Some(FULL);
        let full = profiles.filter(|(n, profile)| hidden(n) && is_full(profile));
        let mut line = Line::from(said.fg(paint.label()));
        match full.count() {
            0 => {}
            full => {
                line.push_span(", ".fg(paint.label()));
                line.push_span(format!("{full} full").fg(paint.clay()));
            }
        }
        line
    }

    fn limit(&self, profile: &Profile) -> Headline {
        display(self.seen, profile).headline(self.seen.now)
    }
}

#[cfg(test)]
mod tests {
    use super::Screen;
    use crate::core::limits::{Limits, Window};
    use crate::ui::dashboard::skin::drawn::{board, draw, rows};
    use crate::ui::dashboard::{Dashboard, Depth, SKINS};

    fn on(name: &str) -> Dashboard {
        board(name, SKINS[0], Depth::None)
    }

    fn told(five_hours: Option<u8>, week: Option<u8>) -> Limits {
        let window = |reported| Window {
            reported,
            ..Window::default()
        };
        Limits {
            five_hours: window(five_hours),
            week: window(week),
        }
    }

    fn others(board: &Dashboard, shown: std::ops::Range<usize>) -> String {
        Screen::of(board).out_of_sight(shown).to_string()
    }

    #[test]
    fn those_out_of_sight_are_counted_and_the_used_up_among_them() {
        let mut board = on("browse");
        board.seen.limits.clear();
        board.seen.usage.clear();
        assert_eq!(others(&board, 0..4), "");
        assert_eq!(others(&board, 0..3), " +1 other");
        assert_eq!(others(&board, 1..2), " +3 others");
        let home = |board: &Dashboard, n: usize| board.rows.profiles[n].home.clone();
        for (percent, said) in [(99, " +3 others"), (100, " +3 others, 1 full")] {
            let first = home(&board, 0);
            board
                .seen
                .limits
                .insert(first, told(Some(3), Some(percent)));
            assert_eq!(others(&board, 1..2), said);
        }
        assert_eq!(others(&board, 0..1), " +3 others", "it is in sight");
        let second = home(&board, 1);
        board.seen.limits.insert(second, told(Some(100), None));
        assert_eq!(others(&board, 2..3), " +3 others, 2 full");
    }

    #[test]
    fn an_agent_without_a_profile_is_counted_and_is_never_full() {
        assert_eq!(others(&on("never-started"), 0..1), " +3 others");
    }

    #[test]
    fn on_the_least_screen_the_selected_limit_is_in_sight() {
        let last = |board: &Dashboard| {
            let shown = rows(&draw(board, (40, 12)));
            shown.into_iter().find(|row| row.contains("other")).unwrap()
        };
        let mut board = on("browse");
        let home = board.rows.current().unwrap().home.clone();
        board
            .seen
            .limits
            .insert(home.clone(), told(Some(96), Some(9)));
        let said = last(&board);
        assert!(said.starts_with(" +3 others"), "{said}");
        assert!(said.ends_with(" 96% 5 h "), "{said}");
        board.seen.limits.insert(home, told(None, None));
        assert_eq!(last(&board).trim(), "+3 others", "nothing is known of it");
    }
}
