//! The row of cards, one a profile: a list lying on its side. As many as fit
//! at their full width go with the selection, and a line under them counts
//! those out of sight at each side.

use std::ops::Range;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};

use super::APART;
use super::ornament::BAR;
use super::windows::{Window, Windows};
use crate::core::agent::AgentKind;
use crate::core::profile::Profile;
use crate::ui::dashboard::absent::state_of;
use crate::ui::dashboard::colours::Depth;
use crate::ui::dashboard::glimpse::out_of_sight;
use crate::ui::dashboard::level::{self, Level};
use crate::ui::dashboard::limit_rows;
use crate::ui::dashboard::limits_display::{Display, display};
use crate::ui::dashboard::list;
use crate::ui::dashboard::rows::Entry;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::skin::digits::large;
use crate::ui::dashboard::skin::in_sight::in_the_middle;
use crate::ui::dashboard::skin::shapes::spot;
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;

/// Three large digits have room in it. Where all the cards leave some of the
/// frame free they are wider, up to the other.
const WIDTH: u16 = 28;
pub(super) const WIDEST: u16 = 40;
pub(super) const HEIGHT: u16 = 15;
/// Between the edge of a card and its words.
const PAD: u16 = 2;
/// Along the top of a card, in its profile's hue.
const BAND: &str = "▀";

/// The lines of a card.
const NAME: u16 = 2;
const PLAN: u16 = 3;
const DIGITS: u16 = 5;
/// Beside the digits, or under them where they leave no room.
const OF_WHAT: u16 = 6;
const UNDER_DIGITS: u16 = 8;
const RESETS: u16 = 9;
const GAUGE: u16 = 10;
const SECOND: u16 = 12;
const SECOND_RESETS: u16 = 13;
const MORE: u16 = 14;

/// Said on a card whose profile starts in this folder, or the shorter where
/// the name needs the room.
const STARTS: [&str; 2] = ["starts here", "here"];

/// Which cards stand in a row, and how wide each is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Row {
    width: u16,
    count: usize,
    shown: Range<usize>,
}

impl Row {
    /// As many of `count` as `room` has at their full width, one at the least.
    pub(super) fn fitting(room: u16, count: usize, selected: usize) -> Self {
        let most = usize::from((room + APART) / (WIDTH + APART)).max(1);
        let fit = most.min(count);
        let each = (room + APART) / fit.max(1) as u16;
        Self {
            width: each.saturating_sub(APART).min(WIDEST),
            count,
            shown: in_the_middle(fit, count, selected),
        }
    }

    pub(super) fn hides_some(&self) -> bool {
        self.shown.len() < self.count
    }

    /// Each card in sight with where it begins.
    fn places(&self) -> impl Iterator<Item = (usize, u16)> {
        let step = self.width + APART;
        self.shown.clone().zip((0..).map(move |n| n * step))
    }

    /// From the first card to the end of the last.
    fn whole_width(&self) -> u16 {
        let all = self.shown.len() as u16 * (self.width + APART);
        all.saturating_sub(APART)
    }
}

pub(super) fn draw(screen: &Screen, frame: &mut Frame, area: Rect) {
    let rows = screen.rows;
    let row = Row::fitting(area.width, rows.count(), rows.selected);
    for (n, x) in row.places() {
        let card = Rect {
            height: HEIGHT,
            width: row.width,
            ..spot(area, x, 0)
        };
        draw_card(screen, n, frame, card.intersection(area));
    }
    draw_hidden(screen, &row, frame, spot(area, 0, HEIGHT));
}

/// `← +3 others` under the first card and `+5 others, 1 full →` under the
/// last.
fn draw_hidden(screen: &Screen, row: &Row, frame: &mut Frame, area: Rect) {
    let area = Rect {
        width: row.whole_width().min(area.width),
        ..area
    };
    let label = screen.look.paint.label();
    // What `out_of_sight` says begins with a blank.
    let mut before = out_of_sight(screen, row.shown.start..row.count);
    if before.width() > 0 {
        before.spans.insert(0, "←".fg(label));
        frame.render_widget(before, area);
    }
    let mut after = out_of_sight(screen, 0..row.shown.end);
    if after.width() > 0 {
        after.push_span(" →".fg(label));
        frame.render_widget(after.right_aligned(), area);
    }
}

fn draw_card(screen: &Screen, n: usize, frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    let is_selected = n == screen.rows.selected;
    let ground = match is_selected {
        true => Role::Selected,
        false => Role::Panel,
    };
    let ground = Style::new().bg(paint.role(ground));
    frame.render_widget(Block::new().style(ground), area);
    let inside = Rect {
        x: area.x + PAD,
        width: area.width.saturating_sub(2 * PAD),
        ..area
    };
    let band = match screen.rows.entry(n) {
        Some(Entry::Profile(profile)) => {
            draw_profile(screen, n, profile, frame, inside);
            paint.hue(n)
        }
        Some(Entry::Absent(kind)) => {
            draw_absent(screen, kind, frame, inside);
            paint.label()
        }
        None => return,
    };
    let band = BAND.repeat(area.width.into()).fg(band);
    frame.render_widget(band, spot(area, 0, 0));
    // Where there is no ground to tell it by.
    if is_selected && paint.depth() == Depth::None {
        for y in NAME..HEIGHT {
            frame.render_widget(BAR, spot(area, 0, y));
        }
    }
}

fn draw_absent(screen: &Screen, kind: AgentKind, frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    let name = kind.agent().title().fg(paint.role(Role::Bright)).bold();
    frame.render_widget(name, spot(area, 0, NAME));
    let state = state_of(screen.seen, kind).fg(paint.label());
    frame.render_widget(state, spot(area, 0, PLAN));
}

fn draw_profile(screen: &Screen, n: usize, profile: &Profile, frame: &mut Frame, area: Rect) {
    let (seen, paint) = (screen.seen, &screen.look.paint);
    let hue = paint.hue(n);
    draw_name(screen, profile, hue, frame, spot(area, 0, NAME));
    let width = usize::from(area.width);
    let plan = list::plan_or_warning(profile, seen, paint.label(), width, paint);
    frame.render_widget(plan, spot(area, 0, PLAN));

    let limits = display(seen, profile);
    if let Display::Empty(why) = &limits {
        let why = Paragraph::new(why.as_str().fg(paint.label())).wrap(Wrap { trim: true });
        let place = Rect {
            height: RESETS - DIGITS,
            ..spot(area, 0, DIGITS)
        };
        return frame.render_widget(why, place);
    }
    let rows = limit_rows::of(&limits, seen.now, hue);
    let Some(windows) = Windows::of(&rows, &limits.tightest_first(seen.now)) else {
        return;
    };
    draw_first(screen, &windows.first, hue, frame, area);
    if let Some(second) = &windows.second {
        draw_second(screen, second, frame, area);
    }
    let more = match windows.more {
        0 => return,
        1 => "and 1 more limit".to_owned(),
        more => format!("and {more} more limits"),
    };
    frame.render_widget(more.fg(paint.label()), spot(area, 0, MORE));
}

/// The name, whole where it can be, and at the right whether it starts here.
fn draw_name(screen: &Screen, profile: &Profile, hue: Color, frame: &mut Frame, area: Rect) {
    let width = usize::from(area.width);
    let mut starts = screen.rows.here.starts.iter();
    let is_told = starts.any(|starts| starts.profile == profile.home);
    let fits = |said: &&str| profile.name.chars().count() + 1 + said.len() <= width;
    let said = STARTS.into_iter().find(fits).unwrap_or(STARTS[1]);
    let (said, taken) = match is_told {
        true => (said, said.len() + 1),
        false => ("", 0),
    };
    let name = head(&profile.name, width.saturating_sub(taken));
    let name = name.fg(screen.look.paint.role(Role::Bright)).bold();
    frame.render_widget(name, area);
    frame.render_widget(Line::from(said.fg(hue)).right_aligned(), area);
}

fn draw_first(screen: &Screen, window: &Window, hue: Color, frame: &mut Frame, area: Rect) {
    let look = screen.look;
    let paint = &look.paint;
    let share = window.share();
    let level = Level::of(share);
    let colour = level.of_number(paint);
    let digits = large(share);
    let end = digits[0].chars().count() as u16 + 1;
    for (line, y) in digits.into_iter().zip(DIGITS..) {
        frame.render_widget(line.fg(colour), spot(area, 0, y));
    }
    if share.is_some() {
        frame.render_widget("%".fg(colour).bold(), spot(area, end, DIGITS));
    }
    let of_what = window.of_what();
    // One cell of the card's own edge is taken where that is all it wants.
    let beside = Rect {
        width: (area.width + 1).saturating_sub(end),
        ..spot(area, end, OF_WHAT)
    };
    let place = match Span::raw(&of_what).width() <= beside.width.into() {
        true => beside,
        false => spot(area, 0, UNDER_DIGITS),
    };
    let text = paint.role(Role::Text);
    let of_what = head(&of_what, place.width.into());
    frame.render_widget(of_what.fg(text), place);
    let width = usize::from(area.width);
    frame.render_widget(window.rest(width).fg(text), spot(area, 0, RESETS));
    let colour = level.colour_from(hue, paint);
    let ornament = look.skin.ornament;
    let gauge = ornament.gauge(share.unwrap_or(0), width, colour, paint);
    frame.render_widget(gauge, spot(area, 0, GAUGE));
}

fn draw_second(screen: &Screen, window: &Window, frame: &mut Frame, area: Rect) {
    let paint = &screen.look.paint;
    let width = usize::from(area.width);
    let share = level::said(window.share());
    let colour = Level::of(window.share()).colour_from(paint.role(Role::Text), paint);
    let name = head(
        &window.name(),
        width.saturating_sub(share.chars().count() + 1),
    );
    let place = spot(area, 0, SECOND);
    frame.render_widget(name.fg(paint.label()), place);
    frame.render_widget(Line::from(share.fg(colour)).right_aligned(), place);
    let rest = window.rest(width).fg(paint.label());
    frame.render_widget(rest, spot(area, 0, SECOND_RESETS));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_many_cards_stand_as_fit_at_their_full_width() {
        for (room, count, shown, width) in [
            (124, 4, 4, 28),
            (123, 4, 3, 38),
            (124, 5, 4, 28),
            (124, 3, 3, 38),
            (124, 1, 1, WIDEST),
            (196, 4, 4, WIDEST),
            (76, 9, 2, 36),
            (60, 9, 2, 28),
            (59, 9, 1, WIDEST),
            (20, 9, 1, 20),
        ] {
            let row = Row::fitting(room, count, 0);
            assert_eq!((row.shown.len(), row.width), (shown, width), "{room}");
            assert_eq!(row.hides_some(), shown < count, "{room}");
            assert!(row.whole_width() <= room, "{room}");
        }
        assert_eq!(Row::fitting(124, 0, 0).places().count(), 0);
    }

    #[test]
    fn the_cards_go_with_the_selection_and_keep_it_in_the_middle() {
        let shown = |selected| Row::fitting(124, 10, selected).shown;
        assert_eq!(shown(0), 0..4);
        assert_eq!(shown(2), 0..4);
        assert_eq!(shown(3), 1..5);
        assert_eq!(shown(8), 6..10);
        assert_eq!(shown(9), 6..10);
        let places: Vec<_> = Row::fitting(124, 10, 3).places().collect();
        assert_eq!(places, [(1, 0), (2, 32), (3, 64), (4, 96)]);
    }
}
