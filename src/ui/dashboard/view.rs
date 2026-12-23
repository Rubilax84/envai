//! The screen as a whole: the skin says where its parts stand; the message,
//! the keys and what stands over the screen are the same in every skin.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Clear, Paragraph, Wrap};

use super::Stands;
use super::paint::Paint;
use super::screen::Screen;
use super::skin::Zones;
use super::{dialog, footer, keys};

/// A longer message leaves no place for what it is about.
const MESSAGE_LINES: u16 = 4;

impl Screen<'_> {
    pub(super) fn draw(&self, frame: &mut Frame) {
        let area = frame.area();
        frame.render_widget(Block::new().style(self.look.paint.ground()), area);
        let keys = keys::of(self, area.width);
        let message = self.message_text();
        let wanted = message.line_count(area.width);
        let wanted = wanted.clamp(1, MESSAGE_LINES.into()) as u16;
        let arrangement = self.look.skin.arrangement;
        let zones = arrangement.zones(area, wanted, keys.height() as u16);
        arrangement.draw_header(self, frame, zones.header);
        arrangement.draw_body(self, frame, zones.body);
        frame.render_widget(message, zones.said);
        let ornament = self.look.skin.ornament;
        let foot = Style::new().bg(self.look.paint.role(ornament.foot()));
        frame.render_widget(Block::new().style(foot), foot_of(area, &zones));
        let keys = footer::held_to(keys, zones.footer.height.into());
        frame.render_widget(Paragraph::new(keys), zones.footer);
        let rule = ornament.rule(zones.rule.width, &self.look.paint);
        frame.render_widget(rule, zones.rule);
        for behind in self.shaded(&zones) {
            super::shade::behind(frame.buffer_mut(), behind, &self.look.paint);
        }
        dialog::draw(self, frame, zones.body);
    }

    /// What fades behind what stands over the screen. The keys below are its
    /// own and stay bright, and so does a message, which speaks of it. The
    /// line kept for a message that is not there fades with the header, so
    /// the bright foot is the keys alone; under a page that leaves the header
    /// bright it would be a dark band in the middle of the screen.
    fn shaded(&self, zones: &Zones) -> Vec<Rect> {
        let header = match self.mode.stands() {
            Stands::Board => return Vec::new(),
            Stands::Page => self.look.skin.arrangement.page_dims_header(),
            Stands::Dialog => true,
        };
        let silent = match self.message {
            Some(Ok(text)) => text.trim().is_empty(),
            Some(Err(_)) => false,
            None => true,
        };
        let mut shaded = vec![zones.body];
        shaded.extend(header.then_some(zones.header));
        shaded.extend((header && silent).then_some(zones.said));
        shaded
    }

    /// The selected profile's own.
    pub(super) fn colour(&self) -> Color {
        self.look.paint.hue(self.rows.selected)
    }

    fn message_text(&self) -> Paragraph<'static> {
        let (message, colour) = match &self.message {
            Some(Ok(message)) => (plain(message), self.look.paint.moss()),
            Some(Err(message)) => (format!("✗ {}", plain(message)), self.look.paint.clay()),
            None => (String::new(), Color::Reset),
        };
        let lines = message.lines().map(|line| Line::from(format!(" {line}")));
        let text = Text::from_iter(lines).fg(colour);
        Paragraph::new(text).wrap(Wrap { trim: false })
    }
}

/// From the rule over the keys to the end of the frame, with what a skin
/// leaves free under them.
fn foot_of(area: Rect, zones: &Zones) -> Rect {
    let foot = Rect {
        y: zones.rule.y,
        height: area.bottom().saturating_sub(zones.rule.y),
        ..area
    };
    foot.intersection(area)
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
