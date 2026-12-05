//! The screen as a whole: the header, the list, and where the rest stands.

use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{
    List, ListItem, ListState, Paragraph, Scrollbar, ScrollbarOrientation, ScrollbarState, Wrap,
};

use super::screen::Screen;
use crate::core::fsutil::tilde;
use crate::core::identity::Login;
use crate::core::profile::Profile;
use crate::core::release::Version;
use crate::ui::ending::Ending;
use crate::ui::listing;
use crate::ui::palette::{self, hue, wants_colours};

/// Below this the list stands above the details instead of beside them.
const SIDE_BY_SIDE: u16 = 80;
const LIST_WIDTH: u16 = 36;
/// A profile in the list: its name and its account, with air under it where
/// there is room for all of them.
const AIRY: u16 = 3;
const TIGHT: u16 = 2;
/// A longer message leaves no place for what it is about.
const MESSAGE_LINES: u16 = 4;

impl Screen<'_> {
    pub(super) fn draw(&self, frame: &mut Frame) {
        let width = frame.area().width;
        let keys = self.keys(width);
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
        self.draw_dialog(frame, body);
    }

    /// The selected profile's own.
    pub(super) fn colour(&self) -> Color {
        tint(hue(self.rows.selected))
    }

    fn draw_header(&self, frame: &mut Frame, area: Rect) {
        let [_, area] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        let eggs = self.rows.profiles.len().min(palette::current().hues.len());
        let mut title = vec![Span::raw(" "), "╰".fg(straw())];
        title.extend((0..eggs).map(|n| "●".fg(tint(hue(n)))));
        title.extend(["╯".fg(straw()), " envai".bold()]);
        title.push(format!(" {}", Version::of_envai()).dim());
        if let Some(installed) = &self.seen.installed {
            title.push(format!("  {installed} is installed").fg(straw()));
        } else if let Some(newer) = &self.seen.newer {
            title.push(format!("  {newer} is out").fg(straw()));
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
                joint.dim(),
                self.rows.profiles[n].name.clone().fg(tint(hue(n))).bold(),
            ]);
        }
        uses.push(Span::raw(" "));
        let taken: usize = uses.iter().map(Span::width).sum();
        let room = usize::from(right.width).saturating_sub(taken + 1);
        let dir = tail(&tilde(&self.rows.here.dir, self.home), room);
        let place = std::iter::once(dir.dim()).chain(uses);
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
            false => (area.height / 2).max(AIRY),
        };
        let each = if count * AIRY <= most { AIRY } else { TIGHT };
        let (direction, first) = match wide {
            true => (Direction::Horizontal, Constraint::Length(LIST_WIDTH)),
            false => {
                let wanted = (count * each).min(most);
                (Direction::Vertical, Constraint::Length(wanted))
            }
        };
        let [list, details] = Layout::new(direction, [first, Constraint::Min(6)]).areas(area);
        self.draw_list(frame, list, each);
        self.draw_details(frame, details);
    }

    fn draw_list(&self, frame: &mut Frame, area: Rect, each: u16) {
        let profiles = self.rows.profiles.iter().enumerate();
        let profiles = profiles.map(|(n, profile)| self.list_lines(n, profile));
        let first = self.rows.profiles.len();
        let absent = self.rows.absent().into_iter().enumerate();
        let absent =
            absent.map(|(n, kind)| self.absent_lines(kind, first + n == self.rows.selected));
        let items = profiles.chain(absent).map(|mut lines| {
            lines.resize(each.into(), Line::raw(""));
            ListItem::new(Text::from(lines))
        });
        let mut state = ListState::default().with_selected(Some(self.rows.selected));
        frame.render_stateful_widget(List::new(items), area, &mut state);
        if self.rows.count() as u16 * each > area.height {
            let bar = Scrollbar::new(ScrollbarOrientation::VerticalRight)
                .begin_symbol(Some("↑"))
                .end_symbol(Some("↓"))
                .style(Style::new().dim());
            let mut state = ScrollbarState::new(self.rows.count()).position(self.rows.selected);
            let [bar_area, _] =
                Layout::horizontal([Constraint::Min(0), Constraint::Length(1)]).areas(area);
            frame.render_stateful_widget(bar, bar_area, &mut state);
        }
    }

    fn list_lines(&self, n: usize, profile: &Profile) -> Vec<Line<'static>> {
        let colour = tint(hue(n));
        let bar = match n == self.rows.selected {
            true => "▌".fg(colour),
            false => Span::raw(" "),
        };
        let dot = if profile.identity.signed_in() {
            " ● ".fg(colour)
        } else {
            " ○ ".dim()
        };
        let name = profile.name.clone();
        let name = match n == self.rows.selected {
            true => name.fg(colour).bold(),
            false => name.fg(colour),
        };
        let mut head = vec![bar.clone(), dot, name];
        match self.seen.ending(profile) {
            Some(Ending::Soon(_)) => head.push("  login ends".fg(straw())),
            Some(Ending::Over) => head.push("  login ended".fg(clay())),
            Some(Ending::Later(_)) | None => {}
        }
        if let Some(plan) = listing::tag(profile) {
            head.extend([Span::raw("  "), badge(plan, colour)]);
        }
        let running = self.seen.running(&profile.home).len();
        if running > 0 {
            head.push(format!("  ▶ {running}").fg(moss()));
        }
        let account = listing::account(profile);
        let account = match profile.identity.login {
            Login::Held | Login::Unseen => account.dim(),
            Login::Absent => account.fg(clay()),
        };
        let below = Line::from(vec![bar, Span::raw("   "), account]);
        vec![Line::from(head), below]
    }

    fn message_text(&self) -> Paragraph<'static> {
        let (message, colour) = match &self.message {
            Some(Ok(message)) => (plain(message), moss()),
            Some(Err(message)) => (format!("✗ {}", plain(message)), clay()),
            None => (String::new(), Color::Reset),
        };
        let lines = message.lines().map(|line| Line::from(format!(" {line}")));
        let text = Text::from_iter(lines).fg(colour);
        Paragraph::new(text).wrap(Wrap { trim: false })
    }
}

/// Text on a block of the profile's colour; brackets where there is none.
pub(super) fn badge(text: &str, colour: Color) -> Span<'static> {
    match colour {
        Color::Reset => Span::raw(format!("[{text}]")),
        colour => Span::styled(
            format!(" {text} "),
            Style::new()
                .bg(colour)
                .fg(Color::Indexed(palette::current().ink))
                .add_modifier(Modifier::BOLD),
        ),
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

pub(super) fn tint(code: u8) -> Color {
    if wants_colours() {
        Color::Indexed(code)
    } else {
        Color::Reset
    }
}

pub(super) fn straw() -> Color {
    tint(palette::current().straw)
}

pub(super) fn moss() -> Color {
    tint(palette::current().moss)
}

pub(super) fn clay() -> Color {
    tint(palette::current().clay)
}
