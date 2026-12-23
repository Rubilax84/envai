//! The selected profile: who it is, its limits, its sessions, where it
//! applies, what codeglance did for it and how it is set up. The top parts
//! stand still; what does not fit under them is a page key away.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Margin, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use super::facts::{CODEGLANCE, SETUP, WHERE};
use super::limits_display::{Display, display};
use super::limits_view::{LimitsView, Much};
use super::paint::Paint;
use super::screen::Screen;
use super::session_rows::SessionRow;
use super::skin::{Heading, noted_at_right};
use super::{absent, facts, session_rows};
use crate::core::identity::Login;
use crate::core::profile::Profile;
use crate::ui::ending::{Ending, RENEW};
use crate::ui::listing;

/// What an empty board says, with the key that mends it.
const NO_PROFILES: &str = "No profiles yet. Press n to make one.";
/// Between the parts of the title.
const GAP: &str = "  ";
const SESSIONS: &str = "sessions";
/// Lines of the scrolled part kept when the sessions have room to spare.
const MIN_REST: u16 = 2;
/// Sessions shown before anything else gives way, where there are so many.
const MIN_ROWS: usize = 3;
/// Lines the scrolled part and the note need beyond the sessions' own.
const NOTE_ROOM: u16 = 3;
/// The details do not touch the list or the edge.
const MARGIN: Margin = Margin {
    horizontal: 2,
    vertical: 0,
};

/// What a profile's details are made of, found out once for a draw.
struct Parts<'a> {
    profile: &'a Profile,
    title: Vec<Line<'static>>,
    limits: Display<'a>,
    rows: Vec<SessionRow>,
    restarts: Vec<String>,
}

pub(super) fn draw(screen: &Screen, frame: &mut Frame, area: Rect) {
    let Some(profile) = screen.rows.current() else {
        match screen.rows.absent_selected() {
            Some(kind) => absent::draw(kind, screen, frame, area),
            None => {
                let said = Paragraph::new(NO_PROFILES).fg(screen.look.paint.label());
                frame.render_widget(said, area.inner(MARGIN));
            }
        }
        return;
    };
    let area = area.inner(MARGIN);
    draw_parts(screen, parts(screen, profile, area.width), frame, area);
}

/// The rows the details need for nothing of them to be left out or
/// scrolled; none where no profile is selected.
pub(super) fn height(screen: &Screen, width: u16) -> u16 {
    let Some(profile) = screen.rows.current() else {
        return 0;
    };
    let width = Rect::new(0, 0, width, 1).inner(MARGIN).width;
    let parts = parts(screen, profile, width);
    let limits = parts.limits_view(screen);
    let rest = rest(screen, profile, width, true);
    [
        line_count(&parts.title, width),
        1,
        limits.height(width, Much::ALL),
        1,
        parts.sessions_height(screen, parts.rows.len()),
        u16::from(parts.under_sessions(screen).is_some()),
        1,
        line_count(&rest, width),
    ]
    .into_iter()
    .sum()
}

fn parts<'a>(screen: &Screen<'a>, profile: &'a Profile, width: u16) -> Parts<'a> {
    Parts {
        profile,
        title: title(screen, profile, screen.colour(), width.into()),
        limits: display(screen.seen, profile),
        rows: session_rows::of(screen.seen, profile, screen.home),
        restarts: session_rows::restarts(screen.seen, profile),
    }
}

impl Parts<'_> {
    fn limits_view<'b>(&'b self, screen: &Screen<'b>) -> LimitsView<'b> {
        LimitsView::of(&self.limits, screen.seen.now, screen.colour(), screen.look)
    }

    /// With their heading and so many rows of them; the line that says there
    /// are none takes as much as one.
    fn sessions_height(&self, screen: &Screen, rows: usize) -> u16 {
        let heading = screen.look.skin.ornament.heading_height();
        heading + (rows as u16).max(1) + self.restarts.len() as u16
    }

    /// What the skin says under the sessions, where there are any.
    fn under_sessions(&self, screen: &Screen) -> Option<Line<'static>> {
        let drawn_by = screen.look.skin.ornament.sessions();
        let under = drawn_by.under(self.profile, &screen.look.paint);
        under.filter(|_| !self.rows.is_empty())
    }

    /// The most that can be said of the limits in `area`. The note is the
    /// first thing a short screen gives up, then what a skin adds in the rows:
    /// the sessions, and that there is more under them, come before both.
    fn much(&self, limits: &LimitsView, screen: &Screen, area: Rect) -> Much {
        let of = |in_rows, note| Much { in_rows, note };
        let height = |much| limits.height(area.width, much);
        let least = self.rows.len().min(MIN_ROWS);
        let others =
            line_count(&self.title, area.width) + 1 + 1 + self.sessions_height(screen, least) + 1;
        let rows = height(of(true, false));
        Much {
            in_rows: area.height >= others + rows + MIN_REST,
            note: area.height >= others + rows + NOTE_ROOM,
        }
    }
}

fn draw_parts(screen: &Screen, parts: Parts, frame: &mut Frame, mut area: Rect) {
    let limits = parts.limits_view(screen);
    let much = parts.much(&limits, screen, area);
    let title = line_count(&parts.title, area.width);
    let title = carve(&mut area, title);
    frame.render_widget(wrapped(parts.title.clone()), title);
    carve(&mut area, 1);
    let height = limits.height(area.width, much);
    limits.draw(much, frame, carve(&mut area, height));
    carve(&mut area, 1);
    draw_sessions(screen, &parts, frame, &mut area);
    carve(&mut area, 1);
    draw_rest(screen, frame, area, parts.profile);
}

/// At the top of `area`, which is then what is left under them.
fn draw_sessions(screen: &Screen, parts: &Parts, frame: &mut Frame, area: &mut Rect) {
    let paint = &screen.look.paint;
    let ornament = screen.look.skin.ornament;
    let drawn_by = ornament.sessions();
    let (profile, rows) = (parts.profile, &parts.rows);
    let restarts = parts.restarts.len() as u16;

    let line = carve(area, ornament.heading_height());
    let mut heading = ornament.heading(Heading::Title(SESSIONS), line.width, paint);
    if let Some(note) = drawn_by.note(screen.seen, profile, paint) {
        heading = noted_at_right(heading, note, line.width);
    }
    frame.render_widget(Paragraph::new(heading), line);

    let least = rows.len().min(MIN_ROWS) as u16;
    let spare = area.height.saturating_sub(restarts + 1 + MIN_REST);
    let shown = (rows.len() as u16).min(spare.max(least)).max(1);
    let table = carve(area, shown);
    match rows.is_empty() {
        true => {
            let said = session_rows::why_none(screen.seen, profile);
            frame.render_widget(Paragraph::new(said).fg(paint.label()), table);
        }
        false => {
            let shown = &rows[..usize::from(shown).min(rows.len())];
            drawn_by.draw(shown, screen.colour(), paint, frame, table);
        }
    }
    for restart in &parts.restarts {
        let line = Paragraph::new(restart.clone()).fg(paint.straw());
        frame.render_widget(line, carve(area, 1));
    }
    // Its key is among those at the bottom too: it takes no line of the rest.
    let fits = || {
        let rest = rest(screen, profile, area.width, false);
        area.height >= 1 + 1 + line_count(&rest, area.width)
    };
    if let Some(under) = parts.under_sessions(screen).filter(|_| fits()) {
        frame.render_widget(under, carve(area, 1));
    }
}

/// Name, plan, account and how long the login lasts, on one line where
/// there is room.
fn title(screen: &Screen, profile: &Profile, colour: Color, width: usize) -> Vec<Line<'static>> {
    let account = listing::account(profile);
    let account = match profile.identity.login {
        Login::Absent => account.fg(screen.look.paint.clay()),
        Login::Held | Login::Unseen => account.fg(screen.look.paint.label()),
    };
    let mut spans = vec![
        profile.name.clone().fg(colour).bold(),
        Span::raw("  "),
        listing::tag(profile).fg(screen.look.paint.label()),
        Span::raw("  "),
        account,
    ];
    let mut lines = Vec::new();
    if let Some(ending) = screen.seen.ending(profile) {
        let (text, tint) = match &ending {
            Ending::Later(left) => (format!("login for {left}"), screen.look.paint.label()),
            Ending::Soon(left) => (format!("login ends in {left}"), screen.look.paint.straw()),
            Ending::Over => ("login ended".to_owned(), screen.look.paint.clay()),
        };
        let ends = text.fg(tint);
        let fits = Line::from(spans.clone()).width() + GAP.len() + ends.width() <= width;
        match fits {
            true => spans.extend([Span::raw(GAP), ends]),
            false => lines.push(Line::from(ends)),
        }
        if ending.is_pressing() {
            lines.push(Line::from(Span::raw(RENEW).fg(screen.look.paint.label())));
        }
    }
    lines.insert(0, Line::from(spans));
    lines
}

/// Where it applies, codeglance and setup, each fact with what it means
/// where that is wanted.
fn rest(screen: &Screen, profile: &Profile, width: u16, explained: bool) -> Vec<Line<'static>> {
    let ornament = screen.look.skin.ornament;
    let heading = |of| ornament.heading(of, width, &screen.look.paint);
    let mut lines = heading(Heading::Title(WHERE));
    lines.extend(facts::places(profile, screen, screen.colour()));
    lines.push(Line::raw(""));
    lines.extend(heading(Heading::Name(CODEGLANCE)));
    lines.extend(facts::codeglance(profile, screen.seen, &screen.look.paint));
    lines.push(Line::raw(""));
    lines.extend(heading(Heading::Title(SETUP)));
    lines.extend(facts::setup(profile, screen, explained, width.into()));
    lines
}

/// The rest under the parts that stand still, scrolled when it overflows.
fn draw_rest(screen: &Screen, frame: &mut Frame, area: Rect, profile: &Profile) {
    let height = |lines: &[Line<'static>]| line_count(lines, area.width);
    let mut lines = rest(screen, profile, area.width, true);
    if height(&lines) > area.height {
        lines = rest(screen, profile, area.width, false);
    }
    let hidden = height(&lines).saturating_sub(area.height);
    let (text_area, hint_area) = match hidden > 0 && area.height > 0 {
        true => {
            let [text, hint] =
                Layout::vertical([Constraint::Min(0), Constraint::Length(1)]).areas(area);
            (text, Some(hint))
        }
        false => (area, None),
    };
    let hidden = height(&lines).saturating_sub(text_area.height);
    let scroll = screen.rows.scroll.get().min(hidden);
    // Under a page or a dialog there is another count of lines: what is
    // left there is found again where it was.
    if *screen.mode == super::Mode::Browse {
        screen.rows.scroll.set(scroll);
    }
    frame.render_widget(wrapped(lines).scroll((scroll, 0)), text_area);
    if let Some(hint_area) = hint_area {
        let more = more_lines(hidden - scroll, &screen.look.paint);
        frame.render_widget(more, hint_area);
    }
}

/// Said at the right under a scrolled text with `below` lines to come.
pub(super) fn more_lines(below: u16, paint: &Paint) -> Line<'static> {
    let more = match below {
        0 => " pgup back ".to_owned(),
        1 => " pgdn 1 more line ".to_owned(),
        more => format!(" pgdn {more} more lines "),
    };
    Line::from(more.fg(paint.label())).right_aligned()
}

fn wrapped(lines: Vec<Line<'static>>) -> Paragraph<'static> {
    Paragraph::new(lines).wrap(Wrap { trim: false })
}

fn line_count(lines: &[Line<'static>], width: u16) -> u16 {
    wrapped(lines.to_vec()).line_count(width) as u16
}

/// The top `height` lines of `area`, or what is left of it; `area` is what
/// remains below them.
fn carve(area: &mut Rect, height: u16) -> Rect {
    let taken = height.min(area.height);
    let top = Rect {
        height: taken,
        ..*area
    };
    area.y += taken;
    area.height -= taken;
    top
}
