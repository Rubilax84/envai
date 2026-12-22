//! The profiles, three lines to each: its name with its plan, and a gauge for
//! the short window and for the long. Where they do not all fit the list goes
//! with the selection, a bar in the frame beside it.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Block;

use super::ornament::BAR;
use super::{panel, tree};
use crate::core::agent::AgentKind;
use crate::core::profile::Profile;
use crate::ui::dashboard::absent::state_of;
use crate::ui::dashboard::colours::Depth;
use crate::ui::dashboard::glimpse::out_of_sight;
use crate::ui::dashboard::level::{self, Level};
use crate::ui::dashboard::limits_display::{Column, Display, display};
use crate::ui::dashboard::list;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::scrollbar;
use crate::ui::dashboard::skin::in_sight::InSight;
use crate::ui::dashboard::skin::shapes::spot;
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;

/// Lines of an entry.
const LINES: u16 = 3;
/// Two entries, the line of what is out of sight and the one the tree begins
/// on: with fewer a list says too little of the others.
pub(super) const LEAST_HEIGHT: u16 = panel::BORDERS + LOW_TOP + 2 * LINES + 1;
/// Lines over the first entry, where there is air and where there is none.
const TOP: u16 = 3;
const LOW_TOP: u16 = 1;
/// Where an entry's ground begins; it ends at the frame.
const ENTRY_AT: u16 = tree::NODE_AT;
const BAR_AT: u16 = ENTRY_AT + 1;
const NAME_AT: u16 = ENTRY_AT + 2;
const GAUGE_AT: u16 = ENTRY_AT + 11;
/// Free cells before the frame, one of them on the entry's ground.
const EDGE: u16 = 2;
const SHARE: u16 = 4;
/// `2 h 10 min`, and in a wide panel the window's own name before it.
const RESETS: (u16, u16) = (10, 18);
/// From this width of the panel on there is more room for it.
const RESETS_GROW_FROM: u16 = 60;
const AT_WORK: &str = " ●";
/// Between a name and what stands at the right of its line.
const APART: usize = 2;
/// Under a long plan or beside it, so much is left of a name.
const LEAST_NAME: usize = 8;

/// The height at which the panel has all of its entries and all of its air.
pub(super) fn wanted(count: usize) -> u16 {
    let entries = u16::try_from(count).unwrap_or(u16::MAX);
    let entries = entries.saturating_mul(LINES + 1);
    entries.saturating_add(panel::BORDERS + TOP)
}

pub(super) struct Profiles<'a> {
    screen: &'a Screen<'a>,
    top: u16,
    sight: InSight,
}

impl<'a> Profiles<'a> {
    pub(super) fn fitting(screen: &'a Screen<'a>, height: u16) -> Self {
        let rows = screen.rows;
        let count = rows.count();
        let top = match wanted(count) <= height {
            true => TOP,
            false => LOW_TOP,
        };
        let room = height.saturating_sub(panel::BORDERS + top);
        Self {
            screen,
            top,
            sight: InSight::fitting(LINES, room, count, rows.selected),
        }
    }

    /// The line of the panel its first entry begins on.
    pub(super) fn first_row(&self) -> u16 {
        1 + self.top
    }

    /// The line the selected entry begins on.
    pub(super) fn selected_row(&self) -> u16 {
        let selected = self.screen.rows.selected;
        let mut rows = self.sight.rows();
        let row = rows.find(|(n, _)| *n == selected);
        self.first_row() + row.map_or(0, |(_, y)| y)
    }

    pub(super) fn draw(&self, frame: &mut Frame, area: Rect) {
        let paint = &self.screen.look.paint;
        panel::draw(paint, frame, area);
        panel::draw_title("profiles", None, paint, frame, area);
        for (n, y) in self.sight.rows() {
            let entry = spot(area, ENTRY_AT, self.first_row() + y);
            let entry = Rect {
                width: entry.width.saturating_sub(1),
                height: LINES,
                ..entry
            };
            self.draw_entry(n, frame, entry.intersection(area));
        }
        tree::draw(self.screen, &self.sight, self.first_row(), frame, area);
        if self.sight.hides_some() {
            let rows = &self.screen.rows;
            let beside = Rect {
                y: area.y + 1,
                height: area.height - panel::BORDERS,
                ..area
            };
            scrollbar::draw(rows.count(), rows.selected, paint, frame, beside);
            let others = out_of_sight(self.screen, self.sight.shown());
            // It begins with a blank.
            let last = spot(panel::inside(area), NAME_AT - 2, area.height - 3);
            frame.render_widget(others, last);
        }
    }

    /// `area` is from the entry's node to the frame.
    fn draw_entry(&self, n: usize, frame: &mut Frame, area: Rect) {
        let paint = &self.screen.look.paint;
        let rows = &self.screen.rows;
        let selected = n == rows.selected;
        let quiet = match selected {
            true => paint.role(Role::Text),
            false => paint.label(),
        };
        if selected {
            let ground = Style::new().bg(paint.role(Role::Selected));
            frame.render_widget(Block::new().style(ground), area);
            if paint.depth() == Depth::None {
                for y in 0..area.height {
                    frame.render_widget(BAR, spot(area, BAR_AT - ENTRY_AT, y));
                }
            }
        }
        let words = Rect {
            width: area.width.saturating_sub(EDGE - 1),
            ..area
        };
        match rows.profiles.get(n) {
            Some(profile) => {
                self.draw_name(profile, quiet, frame, words);
                self.draw_limits(profile, quiet, frame, words);
            }
            None => {
                let absent = rows.absent();
                if let Some(kind) = absent.get(n - rows.profiles.len()) {
                    self.draw_absent(*kind, quiet, frame, words);
                }
            }
        }
    }

    fn draw_absent(&self, kind: AgentKind, quiet: Color, frame: &mut Frame, area: Rect) {
        let bright = self.screen.look.paint.role(Role::Bright);
        let name = kind.agent().title().fg(bright).bold();
        frame.render_widget(name, spot(area, NAME_AT - ENTRY_AT, 0));
        let state = state_of(self.screen.seen, kind).fg(quiet);
        frame.render_widget(state, spot(area, NAME_AT - ENTRY_AT, 1));
    }

    fn draw_name(&self, profile: &Profile, quiet: Color, frame: &mut Frame, area: Rect) {
        let (seen, paint) = (self.screen.seen, &self.screen.look.paint);
        let row = spot(area, NAME_AT - ENTRY_AT, 0);
        let room = usize::from(row.width);
        let mark = match seen.running(&profile.home).is_empty() {
            true => Span::default(),
            false => AT_WORK.fg(paint.moss()),
        };
        let beside = room.saturating_sub(Span::raw(&profile.name).width() + mark.width() + APART);
        let plan = list::plan_or_warning(profile, seen, quiet, beside, paint);
        let most = room.saturating_sub(LEAST_NAME + mark.width() + APART);
        let width = plan.width().min(most);
        let name = head(&profile.name, room - width - mark.width() - APART);
        let name = name.fg(paint.role(Role::Bright)).bold();
        frame.render_widget(Line::from(vec![name, mark]), row);
        let at = NAME_AT - ENTRY_AT + (room - width) as u16;
        frame.render_widget(plan, spot(area, at, 0));
    }

    fn draw_limits(&self, profile: &Profile, quiet: Color, frame: &mut Frame, area: Rect) {
        let limits = display(self.screen.seen, profile);
        let words = NAME_AT - ENTRY_AT;
        if let Display::Empty(why) = &limits {
            return frame.render_widget(why.clone().fg(quiet), spot(area, words, 1));
        }
        let windows = limits.columns(self.screen.seen.now);
        for ((y, window), name) in (1..).zip(windows).zip(["5 hours", "week"]) {
            frame.render_widget(name.fg(quiet), spot(area, words, y));
            self.draw_window(window, quiet, frame, spot(area, 0, y));
        }
    }

    fn draw_window(&self, window: Column, quiet: Color, frame: &mut Frame, row: Rect) {
        let look = self.screen.look;
        let paint = &look.paint;
        let level = Level::of(window.percent);
        let colour = level.colour(paint);
        let resets_width = resets_width(row.width + ENTRY_AT + EDGE);
        let share_at = row.width.saturating_sub(resets_width + 1 + SHARE);
        let gauge_at = GAUGE_AT - ENTRY_AT;
        if let Some(share) = window.percent {
            let width = share_at.saturating_sub(gauge_at + 1).into();
            let gauge = look.skin.ornament.gauge(share, width, colour, paint);
            frame.render_widget(gauge, spot(row, gauge_at, 0));
        }
        let number = match level {
            Level::Low => paint.role(Role::Bright),
            _ => colour,
        };
        let share = level::said(window.percent).fg(number).bold();
        let place = Rect {
            width: SHARE,
            ..spot(row, share_at, 0)
        };
        frame.render_widget(Line::from(share).right_aligned(), place);
        let resets = head(&window.resets(), resets_width.into());
        let resets = match level {
            Level::Red => resets.fg(colour),
            _ => resets.fg(quiet),
        };
        let place = spot(row, share_at + SHARE + 1, 0);
        frame.render_widget(Line::from(resets).right_aligned(), place);
    }
}

fn resets_width(panel: u16) -> u16 {
    let more = panel.saturating_sub(RESETS_GROW_FROM) / 3;
    (RESETS.0 + more).min(RESETS.1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_a_limit_resets_has_more_room_in_a_wide_panel() {
        let of = [46, 60, 62, 63, 72, 84, 200].map(resets_width);
        assert_eq!(of, [10, 10, 10, 11, 14, 18, 18]);
    }
}
