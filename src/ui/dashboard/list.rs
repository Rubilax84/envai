//! The list on the left: a profile takes two lines, its name with its
//! tightest limit, and its plan under it. The selected one has a lighter ground and
//! a bar in its own colour.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{List, ListItem, ListState};

use super::level::Level;
use super::limits_display::display;
use super::paint::Paint;
use super::panel::bar;
use super::screen::Screen;
use super::scrollbar;
use super::tones::Role;
use super::{Rows, Seen, absent};
use crate::core::identity::Login;
use crate::core::profile::Profile;
use crate::ui::ending::Ending;
use crate::ui::listing;

/// The lines of an entry: its name and its plan with air under it where there
/// is room for all of them, then without, then on one line.
const AIRY: u16 = 3;
const TIGHT: u16 = 2;
const COMPACT: u16 = 1;
const NOT_SIGNED_IN: &str = "not signed in";
/// A Claude run under `confine` cannot show whether it is signed in; the
/// title says so in full.
const NOT_SEEN: &str = "login not seen";
const LOGIN_ENDS: &str = "  login ends";
const LOGIN_ENDED: &str = "  login ended";

/// How many lines each entry takes where the list has `most`.
pub(super) fn lines_each(rows: &Rows, most: u16) -> u16 {
    let count = rows.count() as u16;
    let fits = |each: &u16| count.saturating_mul(*each) <= most;
    [AIRY, TIGHT].into_iter().find(fits).unwrap_or(COMPACT)
}

pub(super) fn draw(screen: &Screen, frame: &mut Frame, area: Rect, each: u16) {
    let width = usize::from(area.width);
    let entries = entries(screen, width, each).into_iter();
    let items = entries.map(|lines| ListItem::new(Text::from(lines)));
    let selected = Style::new().bg(screen.look.paint.role(Role::Selected));
    let mut state = ListState::default().with_selected(Some(screen.rows.selected));
    frame.render_stateful_widget(List::new(items).highlight_style(selected), area, &mut state);
    if screen.rows.count() as u16 * each > area.height {
        let [bar_area, _] =
            Layout::horizontal([Constraint::Min(0), Constraint::Length(1)]).areas(area);
        let (count, selected) = (screen.rows.count(), screen.rows.selected);
        scrollbar::draw(count, selected, &screen.look.paint, frame, bar_area);
    }
}

/// The profiles, then the absent agents, each in `each` lines.
pub(super) fn entries(screen: &Screen, width: usize, each: u16) -> Vec<Vec<Line<'static>>> {
    let profiles = screen.rows.profiles.iter().enumerate();
    let profiles = profiles.map(|(n, profile)| profile_lines(screen, n, profile, width, each));
    let first = screen.rows.profiles.len();
    let absent = screen.rows.absent().into_iter().enumerate();
    let absent =
        absent.map(|(n, kind)| absent::lines(kind, screen, first + n == screen.rows.selected));
    let entries = profiles.chain(absent).map(|mut lines| {
        lines.resize(each.into(), Line::raw(""));
        lines
    });
    entries.collect()
}

fn profile_lines(
    screen: &Screen,
    n: usize,
    profile: &Profile,
    width: usize,
    each: u16,
) -> Vec<Line<'static>> {
    let colour = screen.look.paint.hue(n);
    let selected = n == screen.rows.selected;
    let bar = bar(selected, colour, screen.look);
    let at_work = !screen.seen.running(&profile.home).is_empty();
    let dot = match at_work {
        true => " ● ".fg(colour),
        false => " ○ ".fg(screen.look.paint.role(Role::Label)),
    };
    let headline = display(screen.seen, profile).headline(screen.seen.now);
    let level = Level::of(headline.percent);
    let room_beside = |share: &str| {
        let taken = bar.width() + dot.width() + share.chars().count() + 2;
        width.saturating_sub(taken)
    };
    // The name tells the profiles apart, so the window gives way to it.
    let named = profile.name.chars().count() <= room_beside(&headline.said(true));
    let share = headline.said(named);
    let room = room_beside(&share);
    let name = super::talks::head(&profile.name, room);
    let name = match selected {
        true => name.fg(colour).bold(),
        false => name.fg(colour),
    };
    let under = plan(profile, screen.look.paint.label(), &screen.look.paint);
    let taken = bar.width() + dot.width() + name.width() + share.chars().count() + 1;
    let beside = match each == COMPACT && taken + 2 + under.width() < width {
        true => vec![Span::raw("  "), under.clone()],
        false => Vec::new(),
    };
    let used = taken + beside.iter().map(Span::width).sum::<usize>();
    let pad = Span::raw(" ".repeat(width.saturating_sub(used).max(1)));
    let mut head = vec![bar.clone(), dot, name];
    head.extend(beside);
    head.extend([pad, share.fg(level.colour(&screen.look.paint))]);
    let head = Line::from(head);
    match each {
        COMPACT => vec![head],
        _ => {
            let mut second = vec![bar, Span::raw("   "), under];
            second.extend(warning(profile, screen.seen, &screen.look.paint));
            vec![head, Line::from(second)]
        }
    }
}

/// What stands under a profile's name, in `quiet` where all is well.
pub(super) fn plan(profile: &Profile, quiet: Color, paint: &Paint) -> Span<'static> {
    match profile.identity.login {
        Login::Absent => Span::raw(NOT_SIGNED_IN).fg(paint.role(Role::Red)),
        Login::Unseen => Span::raw(NOT_SEEN).fg(quiet),
        Login::Held => Span::raw(listing::tag(profile)).fg(quiet),
    }
}

/// A login that ends soon or has ended is told in the list too, so it is
/// seen without choosing the profile.
pub(super) fn warning(profile: &Profile, seen: &Seen, paint: &Paint) -> Option<Span<'static>> {
    match seen.ending(profile)? {
        Ending::Soon(_) => Some(Span::raw(LOGIN_ENDS).fg(paint.straw())),
        Ending::Over => Some(Span::raw(LOGIN_ENDED).fg(paint.clay())),
        Ending::Later(_) => None,
    }
}

/// Both in `width`; where they do not both fit, the plan gives way.
pub(super) fn plan_or_warning(
    profile: &Profile,
    seen: &Seen,
    quiet: Color,
    width: usize,
    paint: &Paint,
) -> Line<'static> {
    let plan = plan(profile, quiet, paint);
    let Some(warning) = warning(profile, seen, paint) else {
        return Line::from(plan);
    };
    let alone = warning.content.trim_start().to_owned();
    let both = Line::from(vec![plan, warning.clone()]);
    match both.width() <= width {
        true => both,
        false => Line::from(Span::styled(alone, warning.style)),
    }
}
