//! The limits of every profile in one table: a line of its name, and under
//! it its plan with a gauge for the short window and one for the long. Where
//! they do not all fit it goes with the selection, a bar beside it.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::Block;

use super::ornament::BAR;
use crate::core::profile::Profile;
use crate::ui::dashboard::absent::state_of;
use crate::ui::dashboard::colours::Depth;
use crate::ui::dashboard::glimpse::out_of_sight;
use crate::ui::dashboard::level::{self, Level};
use crate::ui::dashboard::limits_display::{Column, Display, display};
use crate::ui::dashboard::list;
use crate::ui::dashboard::screen::Screen;
use crate::ui::dashboard::scrollbar;
use crate::ui::dashboard::talks::head;
use crate::ui::dashboard::tones::Role;

/// The headings and the air under them.
const HEAD: u16 = 2;
/// Lines of an entry. There is air under it where all of them are in sight
/// even so.
const LINES: u16 = 2;
/// The bar of a table that is cut, and the free column before it.
const BESIDE_ENTRIES: u16 = 2;
/// The bar of one that is not selected.
const THIN_BAR: &str = "▌";
/// Cut out of the selected one's corner.
const NOTCH: &str = "◢";
const AT_WORK: &str = "▪";
const NAME_AT: u16 = 3;
const HEADING_AT: u16 = 2;
/// Beyond a gauge: its share, and when it resets.
const SHARE_END: u16 = 5;
const RESETS_AT: u16 = 7;
const BESIDE_GAUGE: u16 = 22;
const WIDEST_GAUGE: u16 = 48;

/// Where the columns begin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Columns {
    first: u16,
    /// From one window's gauge to the next one's.
    step: u16,
    gauge: u16,
}

impl Columns {
    /// In a table so wide, `taken` of it by the bar. The first stays where
    /// it is when the bar comes.
    fn of(width: u16, taken: u16) -> Self {
        let first = if width < 120 { 22 } else { 28 };
        let step = (width - taken - first) / 2;
        Self {
            first,
            step,
            gauge: (step - BESIDE_GAUGE).min(WIDEST_GAUGE),
        }
    }
}

pub(super) struct Table<'a> {
    screen: &'a Screen<'a>,
    columns: Columns,
    air: u16,
    /// The entries in sight.
    shown: std::ops::Range<usize>,
}

impl<'a> Table<'a> {
    /// In no more than `room` lines, the selected one in the middle of those in
    /// sight, but where the list begins or ends.
    pub(super) fn fitting(screen: &'a Screen<'a>, width: u16, room: u16) -> Self {
        let count = screen.rows.count();
        let room = room - HEAD;
        let all_fit = |air| count * usize::from(LINES + air) <= usize::from(room + air);
        let (fit, taken) = match all_fit(0) {
            true => (count, 0),
            // The last line says how many are not in sight.
            false => (usize::from((room - 1) / LINES), BESIDE_ENTRIES),
        };
        let before = screen.rows.selected.saturating_sub(fit / 2);
        let first = before.min(count - fit);
        Self {
            screen,
            columns: Columns::of(width, taken),
            air: u16::from(all_fit(1)),
            shown: first..first + fit,
        }
    }

    pub(super) fn height(&self) -> u16 {
        let entries = self.shown.len() as u16 * (LINES + self.air) - self.air;
        HEAD + entries + u16::from(self.hides_some())
    }

    fn hides_some(&self) -> bool {
        self.shown.len() < self.screen.rows.count()
    }

    pub(super) fn draw(&self, frame: &mut Frame, area: Rect) {
        self.draw_headings(frame, area);
        let mut entries = area;
        if self.hides_some() {
            self.draw_hidden(frame, area);
            entries.width -= BESIDE_ENTRIES;
        }
        for (n, entry) in self.shown.clone().enumerate() {
            let place = Rect {
                y: area.y + HEAD + n as u16 * (LINES + self.air),
                height: LINES,
                ..entries
            };
            self.draw_entry(entry, frame, place.intersection(area));
        }
    }

    /// Under the entries what the others hold, and beside both where in the
    /// list the selected one is: beside a single entry a bar has no room.
    fn draw_hidden(&self, frame: &mut Frame, area: Rect) {
        let rows = &self.screen.rows;
        let beside = Rect {
            y: area.y + HEAD,
            height: area.height - HEAD,
            ..area
        };
        let paint = &self.screen.look.paint;
        scrollbar::draw(rows.count(), rows.selected, paint, frame, beside);
        let last = area.rows().next_back().unwrap_or_default();
        frame.render_widget(out_of_sight(self.screen, self.shown.clone()), last);
    }

    fn draw_headings(&self, frame: &mut Frame, area: Rect) {
        let paint = &self.screen.look.paint;
        let mut put = |x, said: Span<'static>| frame.render_widget(said, from(area, x));
        put(HEADING_AT, "Limits".fg(paint.accent()).bold());
        for (n, window) in [(0, "5 hours"), (1, "week")] {
            let x = self.columns.first + n * self.columns.step;
            put(x, window.fg(paint.label()));
            let resets = x + self.columns.gauge + RESETS_AT;
            put(resets, "resets in".fg(paint.label()));
        }
    }

    fn draw_entry(&self, n: usize, frame: &mut Frame, area: Rect) {
        let paint = &self.screen.look.paint;
        let rows = &self.screen.rows;
        let selected = n == rows.selected;
        let hue = paint.hue(n);
        let has_colour = paint.depth() != Depth::None;
        let (ground, bar) = match selected {
            true => (Role::Selected, BAR.fg(paint.accent())),
            false if has_colour => (Role::Panel, THIN_BAR.fg(hue)),
            false => (Role::Panel, Span::default()),
        };
        let ground = Style::new().bg(paint.role(ground));
        frame.render_widget(Block::new().style(ground), area);
        for row in area.rows() {
            frame.render_widget(bar.clone(), row);
        }
        if selected && has_colour {
            let corner = from(area.rows().next_back().unwrap_or_default(), area.width - 1);
            frame.render_widget(NOTCH.fg(paint.role(Role::Ground)), corner);
        }
        let quiet = match selected {
            true => paint.role(Role::Text),
            false => paint.label(),
        };
        let room = self.columns.first - NAME_AT - 1;
        let place = Rect {
            width: room,
            ..from(area, NAME_AT)
        };
        let Some(profile) = rows.profiles.get(n) else {
            let absent = rows.absent();
            if let Some(kind) = absent.get(n - rows.profiles.len()) {
                let name = kind.agent().title().fg(paint.role(Role::Bright)).bold();
                let state = state_of(self.screen.seen, *kind).fg(quiet);
                // It has no limits: the state may take their place.
                let place = Rect {
                    width: area.width.saturating_sub(NAME_AT + 2),
                    ..place
                };
                draw_name(Line::from(name), Line::from(state), frame, place);
            }
            return;
        };
        let at_work = !self.screen.seen.running(&profile.home).is_empty();
        let name = head(&profile.name, usize::from(room) - 2);
        let mut name = Line::from(name.fg(paint.role(Role::Bright)).bold());
        if at_work {
            name.push_span(format!(" {AT_WORK}").fg(paint.moss()));
        }
        let plan = self.plan(profile, quiet, room);
        draw_name(name, plan, frame, place);
        let gauges = area.rows().next_back().unwrap_or_default();
        self.draw_limits(profile, hue, frame, gauges);
    }

    /// Where a login that ends and the plan do not both fit, the plan goes.
    fn plan(&self, profile: &Profile, quiet: Color, room: u16) -> Line<'static> {
        let paint = &self.screen.look.paint;
        let plan = list::plan(profile, quiet, paint);
        let Some(warning) = list::warning(profile, self.screen.seen, paint) else {
            return Line::from(plan);
        };
        let alone = warning.content.trim_start().to_owned();
        let both = Line::from(vec![plan, warning.clone()]);
        match both.width() <= room.into() {
            true => both,
            false => Line::from(Span::styled(alone, warning.style)),
        }
    }

    fn draw_limits(&self, profile: &Profile, hue: Color, frame: &mut Frame, row: Rect) {
        let limits = display(self.screen.seen, profile);
        if let Display::Empty(why) = &limits {
            let why = why.clone().fg(self.screen.look.paint.label());
            return frame.render_widget(why, from(row, self.columns.first));
        }
        let windows = limits.columns(self.screen.seen.now);
        for (n, window) in (0..).zip(windows) {
            let x = self.columns.first + n * self.columns.step;
            let place = Rect {
                width: self.columns.step,
                ..from(row, x)
            };
            self.draw_window(window, hue, frame, place);
        }
    }

    /// Quiet in the profile's own colour until the limit is near.
    fn draw_window(&self, window: Column, hue: Color, frame: &mut Frame, area: Rect) {
        let look = self.screen.look;
        let paint = &look.paint;
        let level = Level::of(window.percent);
        let gauge = self.columns.gauge;
        let (filled, number) = match level {
            Level::Low => (hue, paint.role(Role::Bright)),
            _ => (level.colour(paint), level.colour(paint)),
        };
        if let Some(share) = window.percent {
            let line = look.skin.ornament.gauge(share, gauge.into(), filled, paint);
            frame.render_widget(line, area);
        }
        let share = level::said(window.percent).fg(number).bold();
        let place = Rect {
            width: SHARE_END,
            ..from(area, gauge)
        };
        frame.render_widget(Line::from(share).right_aligned(), place);
        let resets = match level {
            Level::Red => paint.clay(),
            _ => paint.label(),
        };
        let place = Rect {
            width: area.width.saturating_sub(gauge + RESETS_AT + 1),
            ..from(area, gauge + RESETS_AT)
        };
        frame.render_widget(window.resets().fg(resets), place);
    }
}

fn draw_name(name: Line, under: Line, frame: &mut Frame, area: Rect) {
    for (line, row) in [name, under].into_iter().zip(area.rows()) {
        frame.render_widget(line, row);
    }
}

/// `area` without its first `x` cells.
fn from(area: Rect, x: u16) -> Rect {
    let x = x.min(area.width);
    Rect {
        x: area.x + x,
        width: area.width - x,
        ..area
    }
}
