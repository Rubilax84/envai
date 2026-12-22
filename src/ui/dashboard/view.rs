//! The screen as a whole: the header, the list, and where the rest stands.

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};

use super::paint::Paint;
use super::screen::Screen;
use super::tones::Role;
use crate::core::fsutil::tilde;
use crate::core::release::Version;

/// Below this the list stands above the details instead of beside them.
const SIDE_BY_SIDE: u16 = 100;
const LIST_WIDTH: u16 = 30;
/// A profile in the list: its name and its plan with air under it where
/// there is room for all of them, then without, then on one line.
const AIRY: u16 = 3;
const TIGHT: u16 = 2;
pub(super) const COMPACT: u16 = 1;
/// Stacked, the list takes at most this part of the body.
const STACKED_SHARE: u16 = 3;
/// A blank line between a stacked list and the title under it, so the title
/// does not read as one more profile.
const STACKED_GAP: u16 = 1;
/// A longer message leaves no place for what it is about.
const MESSAGE_LINES: u16 = 4;

impl Screen<'_> {
    pub(super) fn draw(&self, frame: &mut Frame) {
        let width = frame.area().width;
        frame.render_widget(Block::new().style(self.paint.ground()), frame.area());
        let keys = self.keys(width, frame.area().height);
        let message = self.message_text();
        let wanted = message.line_count(width).clamp(1, MESSAGE_LINES.into()) as u16;
        let [header, body, said, footer] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(6),
            Constraint::Length(wanted),
            Constraint::Length(keys.height() as u16),
        ])
        .areas(frame.area());
        self.draw_header(frame, header);
        self.draw_body(frame, body);
        frame.render_widget(message, said);
        frame.render_widget(Paragraph::new(keys), footer);
        if self.has_dialog() {
            let behind = self.behind_dialog(header, body, said);
            super::shade::behind(frame.buffer_mut(), behind, self.paint);
        }
        self.draw_dialog(frame, body);
    }

    /// What a dialog shades. The keys below are the dialog's own and stay
    /// bright, and so does a message, which speaks of it; the line kept for a
    /// message that is not there is shaded, so the bright foot is the keys alone.
    fn behind_dialog(&self, header: Rect, body: Rect, said: Rect) -> Rect {
        let behind = header.union(body);
        match self.message {
            Some(Ok(text)) if text.trim().is_empty() => behind.union(said),
            Some(_) => behind,
            None => behind.union(said),
        }
    }

    /// Anything but browsing stands over the screen.
    fn has_dialog(&self) -> bool {
        !matches!(self.mode, super::Mode::Browse)
    }

    /// The selected profile's own.
    pub(super) fn colour(&self) -> Color {
        self.paint.hue(self.rows.selected)
    }

    fn draw_header(&self, frame: &mut Frame, area: Rect) {
        let [_, area] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        let mut title = vec![
            Span::raw(" "),
            "envai".fg(self.paint.role(Role::Bright)).bold(),
        ];
        title.push(format!(" {}", Version::of_envai()).fg(self.paint.label()));
        if let Some(installed) = &self.seen.installed {
            title.push(format!("  {installed} is installed").fg(self.paint.straw()));
        } else if let Some(newer) = &self.seen.newer {
            title.push(format!("  {newer} is out").fg(self.paint.straw()));
        }
        if let Some(hint) = self.seen.quarantine.hint() {
            title.push(format!("  {hint}").fg(self.paint.clay()));
        }
        if let Some(badge) = super::rooms::badge(self.seen.rooms.rows.as_deref()) {
            title.push(format!("  {badge}").fg(self.paint.clay()));
        }
        let title = Line::from(title);
        let halves = [Constraint::Length(title.width() as u16), Constraint::Min(0)];
        let [left, right] = Layout::horizontal(halves).areas(area);
        frame.render_widget(Paragraph::new(title), left);

        let mut uses = Vec::new();
        for starts in &self.rows.here.starts {
            let Some(n) = self
                .rows
                .profiles
                .iter()
                .position(|p| p.home == starts.profile)
            else {
                continue;
            };
            let joint = if uses.is_empty() { " uses " } else { " and " };
            uses.extend([
                joint.fg(self.paint.label()),
                self.rows.profiles[n]
                    .name
                    .clone()
                    .fg(self.paint.hue(n))
                    .bold(),
            ]);
        }
        uses.push(Span::raw(" "));
        let taken: usize = uses.iter().map(Span::width).sum();
        let room = usize::from(right.width).saturating_sub(taken + 1);
        let dir = tail(&tilde(&self.rows.here.dir, self.home), room);
        let place = std::iter::once(dir.fg(self.paint.label())).chain(uses);
        frame.render_widget(
            Paragraph::new(Line::from_iter(place)).right_aligned(),
            right,
        );
    }

    fn draw_body(&self, frame: &mut Frame, area: Rect) {
        let wide = area.width >= SIDE_BY_SIDE;
        let count = self.rows.count() as u16;
        let most = match wide {
            true => area.height,
            false => (area.height / STACKED_SHARE).max(1),
        };
        let each = [AIRY, TIGHT]
            .into_iter()
            .find(|each| count * each <= most)
            .unwrap_or(COMPACT);
        let (direction, first) = match wide {
            true => (Direction::Horizontal, Constraint::Length(LIST_WIDTH)),
            false => {
                let wanted = (count * each).min(most);
                (Direction::Vertical, Constraint::Length(wanted))
            }
        };
        let apart = if wide { 0 } else { STACKED_GAP };
        let [list, details] = Layout::new(direction, [first, Constraint::Min(6)])
            .spacing(apart)
            .areas(area);
        self.draw_list(frame, list, each);
        self.draw_details(frame, details);
    }

    fn message_text(&self) -> Paragraph<'static> {
        let (message, colour) = match &self.message {
            Some(Ok(message)) => (plain(message), self.paint.moss()),
            Some(Err(message)) => (format!("✗ {}", plain(message)), self.paint.clay()),
            None => (String::new(), Color::Reset),
        };
        let lines = message.lines().map(|line| Line::from(format!(" {line}")));
        let text = Text::from_iter(lines).fg(colour);
        Paragraph::new(text).wrap(Wrap { trim: false })
    }
}

/// A message made for the terminal, without its colours and codes.
fn plain(message: &str) -> String {
    crate::core::text::printable_lines(&console::strip_ansi_codes(message))
}

/// The end of a text says more than its beginning: what is being typed, or
/// the folder at the end of a path.
pub(super) fn tail(text: &str, width: usize) -> String {
    let long = text.chars().count();
    match long > width {
        true => std::iter::once('…')
            .take(width)
            .chain(text.chars().skip(long + 1 - width.max(1)))
            .collect(),
        false => text.into(),
    }
}

/// A dialog's place, blank and on the ground again.
pub(super) fn clear(frame: &mut Frame, area: Rect, paint: &Paint) {
    frame.render_widget(Clear, area);
    frame.render_widget(Block::new().style(paint.ground()), area);
}
