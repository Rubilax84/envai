//! The profiles on their panel: a name with its tightest limit, a gauge of it
//! and the plan. Where they do not all fit the list goes with the selection,
//! a bar at its edge.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Block;

use super::ornament::BAR;
use crate::core::agent::AgentKind;
use crate::core::profile::Profile;
use crate::ui::dashboard::absent::state_of;
use crate::ui::dashboard::glimpse::out_of_sight;
use crate::ui::dashboard::key_table;
use crate::ui::dashboard::level::{self, Level};
use crate::ui::dashboard::limits_display::{Display, Headline, display};
use crate::ui::dashboard::list;
use crate::ui::dashboard::next::Facts;
use crate::ui::dashboard::rows::Entry;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::scrollbar;
use crate::ui::dashboard::skin::in_sight::InSight;
use crate::ui::dashboard::skin::shapes::spot;
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;

pub(super) const WIDTH: u16 = 36;
/// The free line over the first entry.
const TOP: u16 = 1;
/// Lines of an entry, and of one with air on its own ground over its name.
const LINES: u16 = 3;
const AIRY: u16 = 4;
/// Two entries and the line of what is out of sight: with fewer a list says
/// too little of the others.
pub(super) const LEAST_HEIGHT: u16 = TOP + 2 * LINES + 1;
const NAME_AT: u16 = 3;
/// Of a line, for the words and the gauge.
const WORDS: u16 = 30;
/// The free line under the key at the foot.
const UNDER_KEY: u16 = 1;

/// How the entries stand in the panel.
struct Stood {
    sight: InSight,
    /// Lines of an entry over its name.
    over_name: u16,
    /// Lines of the selected one's ground.
    ground: u16,
}

impl Stood {
    fn fitting(height: u16, count: usize, selected: usize) -> Self {
        let room = height.saturating_sub(TOP);
        let airy = count * usize::from(AIRY + 1) <= usize::from(room + 1);
        let (lines, over_name, ground) = match airy {
            true => (AIRY, 1, AIRY + 1),
            false => (LINES, 0, LINES),
        };
        Self {
            sight: InSight::fitting(lines, room, count, selected),
            over_name,
            ground,
        }
    }
}

pub(super) fn draw(screen: &Screen, frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    let rows = screen.rows;
    let panel = Style::new().bg(paint.role(Role::Panel));
    frame.render_widget(Block::new().style(panel), area);
    let stood = Stood::fitting(area.height, rows.count(), rows.selected);
    for (n, y) in stood.sight.rows() {
        let top = spot(area, 0, TOP + y);
        if n == rows.selected {
            draw_ground(screen, frame, with_height(top, stood.ground, area));
        }
        let words = spot(area, NAME_AT, TOP + y + stood.over_name);
        let words = Rect {
            width: WORDS,
            ..words
        };
        draw_entry(screen, n, frame, with_height(words, LINES, area));
    }
    if stood.sight.hides_some() {
        return draw_hidden(screen, &stood.sight, frame, area);
    }
    draw_new(screen, TOP + stood.sight.height(), frame, area);
}

fn with_height(place: Rect, height: u16, within: Rect) -> Rect {
    Rect { height, ..place }.intersection(within)
}

fn draw_ground(screen: &Screen, frame: &mut Frame, area: Rect) {
    let ground = Style::new().bg(screen.look.paint.role(Role::Selected));
    frame.render_widget(Block::new().style(ground), area);
    for row in area.rows() {
        frame.render_widget(BAR.fg(screen.colour()), row);
    }
}

/// What the entries out of sight hold, and where among all the selected one
/// is.
fn draw_hidden(screen: &Screen, sight: &InSight, frame: &mut Frame, area: Rect) {
    let rows = screen.rows;
    scrollbar::draw(rows.count(), rows.selected, &screen.look.paint, frame, area);
    // It begins with a blank.
    let last = spot(area, NAME_AT - 1, TOP + sight.height() - 1);
    frame.render_widget(out_of_sight(screen, sight.shown()), last);
}

/// The key that makes one more, at the foot, with air over it.
fn draw_new(screen: &Screen, used: u16, frame: &mut Frame, area: Rect) {
    let Some(key) = key_table::called("new", &Facts::shown_on(screen)) else {
        return;
    };
    let y = area.height.saturating_sub(UNDER_KEY + 1);
    if y > used {
        let paint = &screen.look.paint;
        let said = vec![
            key.fg(paint.role(Role::Bright)).bold(),
            " new profile".fg(paint.label()),
        ];
        frame.render_widget(Line::from(said), spot(area, NAME_AT, y));
    }
}

fn draw_entry(screen: &Screen, n: usize, frame: &mut Frame, area: Rect) {
    match screen.rows.entry(n) {
        Some(Entry::Profile(profile)) => draw_profile(screen, n, profile, frame, area),
        Some(Entry::Absent(kind)) => draw_absent(screen, kind, frame, area),
        None => {}
    }
}

fn draw_absent(screen: &Screen, kind: AgentKind, frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    let name = kind.agent().title().fg(paint.role(Role::Bright)).bold();
    frame.render_widget(name, spot(area, 0, 0));
    let state = state_of(screen.seen, kind).fg(paint.label());
    frame.render_widget(state, spot(area, 0, 1));
}

fn draw_profile(screen: &Screen, n: usize, profile: &Profile, frame: &mut Frame, area: Rect) {
    let (seen, look) = (screen.seen, screen.look);
    let paint = &look.paint;
    let width = usize::from(area.width);
    let limits = display(seen, profile);
    let headline = limits.headline(seen.now);
    let level = Level::of(headline.percent);
    let under_name = spot(area, 0, 1);
    let share = match &limits {
        Display::Empty(why) => {
            frame.render_widget(head(why, width).fg(paint.label()), under_name);
            Line::default()
        }
        _ => {
            let colour = level.colour_from(paint.hue(n), paint);
            let share = headline.percent.unwrap_or(0);
            let gauge = look.skin.ornament.gauge(share, width, colour, paint);
            frame.render_widget(gauge, under_name);
            share_of(&headline, profile.name.chars().count(), width, screen)
        }
    };
    let room = width.saturating_sub(share.width() + 1);
    let name = head(&profile.name, room);
    let name = name.fg(paint.role(Role::Bright)).bold();
    frame.render_widget(name, spot(area, 0, 0));
    frame.render_widget(share.right_aligned(), spot(area, 0, 0));
    let plan = list::plan_or_warning(profile, seen, paint.label(), width, paint);
    frame.render_widget(plan, spot(area, 0, 2));
}

/// `week 82%`, the window named only where the profile's name has room beside
/// it: that one tells them apart.
fn share_of(headline: &Headline, name: usize, width: usize, screen: &Screen) -> Line<'static> {
    let paint = &screen.look.paint;
    let share = level::said(headline.percent);
    let colour = Level::of(headline.percent).of_number(paint);
    let share = Span::from(share).fg(colour).bold();
    let window = headline.window.as_ref().map(|window| format!("{window} "));
    let window = window.map(|window| window.fg(paint.label()));
    let fits = |window: &Span| name + 1 + window.width() + share.width() <= width;
    let window = window.filter(fits);
    Line::from_iter(window.into_iter().chain([share]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_air_goes_from_the_entries_before_one_of_them_does() {
        // Four of them take 19 lines with all their air, 15 with a line of it
        // between them and 12 without; a line is over them.
        for (height, shown, step, ground) in [
            (20, 4, 5, 5),
            (19, 4, 4, 3),
            (16, 4, 4, 3),
            (15, 4, 3, 3),
            (13, 4, 3, 3),
            (12, 3, 3, 3),
            (LEAST_HEIGHT, 2, 3, 3),
        ] {
            let stood = Stood::fitting(height, 4, 0);
            let rows: Vec<_> = stood.sight.rows().collect();
            assert_eq!(rows.len(), shown, "{height}");
            assert_eq!(rows[1].1, step, "{height}");
            assert_eq!(stood.ground, ground, "{height}");
            assert_eq!(stood.over_name, u16::from(ground == 5), "{height}");
            assert!(TOP + stood.sight.height() <= height, "{height}");
        }
    }
}
