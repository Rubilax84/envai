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
use super::paint::Paint;
use super::screen::Screen;
use super::session_rows::SessionRow;
use super::{limits_view, session_rows, sessions_view};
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

impl Screen<'_> {
    pub(super) fn draw_details(&self, frame: &mut Frame, area: Rect) {
        let Some(profile) = self.rows.current() else {
            match self.rows.absent_selected() {
                Some(kind) => self.draw_absent(kind, frame, area),
                None => {
                    let said = Paragraph::new(NO_PROFILES).fg(self.look.paint.label());
                    frame.render_widget(said, area.inner(MARGIN));
                }
            }
            return;
        };
        let area = area.inner(MARGIN);
        self.draw_parts(self.parts(profile, area.width), frame, area);
    }

    /// The rows the details need for nothing of them to be left out or
    /// scrolled; none where no profile is selected.
    pub(super) fn details_height(&self, width: u16) -> u16 {
        let Some(profile) = self.rows.current() else {
            return 0;
        };
        let width = Rect::new(0, 0, width, 1).inner(MARGIN).width;
        let parts = self.parts(profile, width);
        let rest = self.rest(profile, width, true);
        [
            line_count(&parts.title, width),
            1,
            limits_view::height(&parts.limits, width, true, self.look),
            1,
            self.look.skin.ornament.heading_height(),
            (parts.rows.len() as u16).max(1),
            parts.restarts.len() as u16,
            1,
            line_count(&rest, width),
        ]
        .into_iter()
        .sum()
    }

    fn parts<'b>(&'b self, profile: &'b Profile, width: u16) -> Parts<'b> {
        Parts {
            profile,
            title: self.title(profile, self.colour(), width.into()),
            limits: display(self.seen, profile),
            rows: session_rows::of(self.seen, profile, self.home),
            restarts: session_rows::restarts(self.seen, profile),
        }
    }

    fn draw_parts(&self, parts: Parts, frame: &mut Frame, mut area: Rect) {
        let ornament = self.look.skin.ornament;
        let paint = &self.look.paint;
        let Parts {
            profile,
            title,
            limits,
            rows,
            restarts,
        } = parts;
        let title_height = line_count(&title, area.width);
        let title = wrapped(title);
        let width = area.width;
        let limits_height = |with_note| limits_view::height(&limits, width, with_note, self.look);
        let at_least = (rows.len().min(MIN_ROWS) as u16).max(1);
        // The note under the gauges is the first thing a short screen gives up:
        // the sessions come before it.
        let sections = title_height + 1 + limits_height(false) + 1 + ornament.heading_height();
        let needed = sections + at_least + restarts.len() as u16 + 1;
        let with_note =
            limits_height(true) != limits_height(false) && area.height >= needed + NOTE_ROOM;
        let head = carve(&mut area, title_height);
        frame.render_widget(title, head);
        carve(&mut area, 1);
        let wanted = limits_height(with_note);
        let limits_area = carve(&mut area, wanted);
        limits_view::draw(
            frame,
            limits_area,
            &limits,
            self.seen.now,
            with_note,
            self.look,
        );
        carve(&mut area, 1);
        let line = carve(&mut area, ornament.heading_height());
        let heading = ornament.heading(SESSIONS, line.width, paint);
        frame.render_widget(Paragraph::new(heading), line);
        let spare = area
            .height
            .saturating_sub(restarts.len() as u16 + 1 + MIN_REST);
        let shown = (rows.len() as u16).min(spare.max(at_least)).max(1);
        let table = carve(&mut area, shown);
        match rows.is_empty() {
            true => {
                let said = session_rows::why_none(self.seen, profile);
                frame.render_widget(Paragraph::new(said).fg(paint.label()), table);
            }
            false => {
                let shown = &rows[..usize::from(shown).min(rows.len())];
                sessions_view::draw(frame, table, shown, self.colour(), paint);
            }
        }
        for restart in restarts {
            let line = Paragraph::new(restart).fg(paint.straw());
            frame.render_widget(line, carve(&mut area, 1));
        }
        carve(&mut area, 1);
        self.draw_rest(frame, area, profile);
    }

    /// Name, plan, account and how long the login lasts, on one line where
    /// there is room.
    fn title(&self, profile: &Profile, colour: Color, width: usize) -> Vec<Line<'static>> {
        let account = listing::account(profile);
        let account = match profile.identity.login {
            Login::Absent => account.fg(self.look.paint.clay()),
            Login::Held | Login::Unseen => account.fg(self.look.paint.label()),
        };
        let mut spans = vec![
            profile.name.clone().fg(colour).bold(),
            Span::raw("  "),
            listing::tag(profile).fg(self.look.paint.label()),
            Span::raw("  "),
            account,
        ];
        let mut lines = Vec::new();
        if let Some(ending) = self.seen.ending(profile) {
            let (text, tint) = match &ending {
                Ending::Later(left) => (format!("login for {left}"), self.look.paint.label()),
                Ending::Soon(left) => (format!("login ends in {left}"), self.look.paint.straw()),
                Ending::Over => ("login ended".to_owned(), self.look.paint.clay()),
            };
            let ends = text.fg(tint);
            let fits = Line::from(spans.clone()).width() + GAP.len() + ends.width() <= width;
            match fits {
                true => spans.extend([Span::raw(GAP), ends]),
                false => lines.push(Line::from(ends)),
            }
            if ending.is_pressing() {
                lines.push(Line::from(Span::raw(RENEW).fg(self.look.paint.label())));
            }
        }
        lines.insert(0, Line::from(spans));
        lines
    }

    /// Where it applies, codeglance and setup, each fact with what it means
    /// where that is wanted.
    fn rest(&self, profile: &Profile, width: u16, explained: bool) -> Vec<Line<'static>> {
        let ornament = self.look.skin.ornament;
        let heading = |name| ornament.heading(name, width, &self.look.paint);
        let mut lines = heading(WHERE);
        lines.extend(self.places(profile, self.colour()));
        lines.push(Line::raw(""));
        lines.extend(heading(CODEGLANCE));
        lines.extend(self.codeglance(profile));
        lines.push(Line::raw(""));
        lines.extend(heading(SETUP));
        lines.extend(self.facts(profile, explained, width.into()));
        lines
    }

    /// The rest under the parts that stand still, scrolled when it overflows.
    fn draw_rest(&self, frame: &mut Frame, area: Rect, profile: &Profile) {
        let height = |lines: &[Line<'static>]| line_count(lines, area.width);
        let mut lines = self.rest(profile, area.width, true);
        if height(&lines) > area.height {
            lines = self.rest(profile, area.width, false);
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
        let scroll = self.rows.scroll.get().min(hidden);
        // Under a page or a dialog there is another count of lines: what is
        // left there is found again where it was.
        if *self.mode == super::Mode::Browse {
            self.rows.scroll.set(scroll);
        }
        frame.render_widget(wrapped(lines).scroll((scroll, 0)), text_area);
        if let Some(hint_area) = hint_area {
            let more = more_lines(hidden - scroll, &self.look.paint);
            frame.render_widget(more, hint_area);
        }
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
