use ratatui::Frame;
use ratatui::layout::{Constraint, Direction, Flex, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{
    Block, BorderType, Clear, List, ListItem, ListState, Padding, Paragraph, Wrap,
};

use super::{Dashboard, Field, Mode};
use crate::core::fsutil::tilde;
use crate::core::profile::{Kind, Profile};
use crate::ui::listing::{self, Row};
use crate::ui::report;
use crate::ui::theme::{CLAY, HUES, MOSS, STRAW, hue};

/// Below this the list stands above the details instead of beside them.
const SIDE_BY_SIDE: u16 = 80;
const LIST_WIDTH: u16 = 36;
/// A profile in the list: its name, its account, and the air under it.
const ITEM_HEIGHT: u16 = 3;
const LABEL: usize = 10;
const COMMON_KEYS: [(&str, &str); 3] =
    [("n", "new profile"), ("o", "own login here"), ("q", "quit")];

impl Dashboard {
    pub fn draw(&self, frame: &mut Frame) {
        let keys = self.keys(frame.area().width);
        let [header, body, footer] = Layout::vertical([
            Constraint::Length(3),
            Constraint::Min(6),
            Constraint::Length(keys.height() as u16 + 1),
        ])
        .areas(frame.area());
        self.draw_header(frame, header);
        self.draw_body(frame, body);
        self.draw_footer(frame, footer, keys);
        self.draw_dialog(frame, body);
    }

    /// The selected profile's own.
    fn colour(&self) -> Color {
        tint(hue(self.selected))
    }

    fn draw_header(&self, frame: &mut Frame, area: Rect) {
        let [_, area] = Layout::vertical([Constraint::Length(1), Constraint::Min(0)]).areas(area);
        let mut title = vec![Span::raw(" "), "╰".fg(straw())];
        title.extend((0..self.profiles.len().min(HUES.len())).map(|n| "●".fg(tint(hue(n)))));
        title.extend(["╯".fg(straw()), " envai".bold()]);
        let title = Line::from(title);
        let halves = [Constraint::Length(title.width() as u16), Constraint::Min(0)];
        let [left, right] = Layout::horizontal(halves).areas(area);
        frame.render_widget(Paragraph::new(title), left);
        let dir = tilde(&self.here.dir, &self.home);
        let mut place = vec![dir.dim()];
        let starts = &self.here.starts.profile;
        if let Some(n) = self.profiles.iter().position(|p| p.home == *starts) {
            place.extend([
                " uses ".dim(),
                self.profiles[n].name.clone().fg(tint(hue(n))).bold(),
            ]);
        }
        place.push(Span::raw(" "));
        frame.render_widget(Paragraph::new(Line::from(place)).right_aligned(), right);
    }

    fn draw_body(&self, frame: &mut Frame, area: Rect) {
        let wide = area.width >= SIDE_BY_SIDE;
        let (direction, first) = match wide {
            true => (Direction::Horizontal, Constraint::Length(LIST_WIDTH)),
            false => {
                let wanted = self.profiles.len() as u16 * ITEM_HEIGHT;
                let most = (area.height / 2).max(ITEM_HEIGHT);
                (Direction::Vertical, Constraint::Length(wanted.min(most)))
            }
        };
        let [list, details] = Layout::new(direction, [first, Constraint::Min(6)]).areas(area);
        self.draw_list(frame, list);
        self.draw_details(frame, details);
    }

    fn draw_list(&self, frame: &mut Frame, area: Rect) {
        let items = self.profiles.iter().enumerate().map(|(n, profile)| {
            let colour = tint(hue(n));
            let signed_in = profile.identity.signed_in;
            let bar = match n == self.selected {
                true => "▌".fg(colour),
                false => Span::raw(" "),
            };
            let dot = if signed_in {
                " ● ".fg(colour)
            } else {
                " ○ ".dim()
            };
            let name = profile.name.clone();
            let name = match n == self.selected {
                true => name.fg(colour).bold(),
                false => name.fg(colour),
            };
            let mut head = vec![bar.clone(), dot, name];
            if let Some(plan) = listing::plan(profile) {
                head.extend([Span::raw("  "), badge(plan, colour)]);
            }
            let account = listing::account(profile);
            let account = if signed_in {
                account.dim()
            } else {
                account.fg(clay())
            };
            let below = Line::from(vec![bar, Span::raw("   "), account]);
            ListItem::new(Text::from(vec![Line::from(head), below, Line::raw("")]))
        });
        let mut state = ListState::default().with_selected(Some(self.selected));
        frame.render_stateful_widget(List::new(items), area, &mut state);
    }

    fn draw_details(&self, frame: &mut Frame, area: Rect) {
        let Some(profile) = self.current() else {
            return;
        };
        let colour = self.colour();
        let mut title = vec![
            Span::raw(" "),
            profile.name.clone().fg(colour).bold(),
            Span::raw(" "),
        ];
        if let Some(plan) = listing::plan(profile) {
            title.extend([badge(plan, colour), Span::raw(" ")]);
        }
        let mut lines = vec![Line::raw("")];
        lines.extend(self.facts(profile));
        lines.push(Line::raw(""));
        lines.extend(self.places(profile, colour));
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(colour))
            .title(Line::from(title));
        let details = Paragraph::new(lines)
            .wrap(Wrap { trim: false })
            .block(block);
        frame.render_widget(details, area);
    }

    fn facts(&self, profile: &Profile) -> Vec<Line<'static>> {
        let signed_in = profile.identity.signed_in;
        let account = listing::account(profile);
        let account = if signed_in {
            account.fg(moss())
        } else {
            account.fg(clay())
        };
        let mut lines = vec![fact("Account", account)];
        if let Some(company) = profile.identity.company.clone().filter(|_| signed_in) {
            lines.push(fact("Company", Span::raw(company)));
        }
        lines.push(fact("Home", Span::raw(tilde(&profile.home, &self.home))));
        if profile.kind == Kind::Usual {
            lines.push(fact(
                "",
                "Your usual Claude. envai leaves it as it is.".dim(),
            ));
            return lines;
        }
        let record = profile.record.clone().unwrap_or_default();
        for (label, value) in report::settings_facts(&record, &self.home) {
            lines.push(fact(label, Span::raw(value)));
        }
        lines
    }

    fn places(&self, profile: &Profile, colour: Color) -> Vec<Line<'static>> {
        let rows = listing::rows(profile, &self.here.starts, &self.home);
        if rows.is_empty() {
            let hint = "Not used in any folder. Press u to use it in this one.";
            return vec![Line::from(format!(" {hint}").dim())];
        }
        let last = rows.len() - 1;
        let line = |(n, row): (usize, &Row)| {
            let branch = if n == last { " ╰ " } else { " ├ " };
            let mut spans = vec![branch.fg(colour), Span::raw(row.place.clone())];
            if !row.note.is_empty() {
                spans.push(format!("  {}", row.note).dim());
            }
            if row.here {
                spans.push("  ◀ you are here".fg(straw()));
            }
            Line::from(spans)
        };
        rows.iter().enumerate().map(line).collect()
    }

    fn draw_footer(&self, frame: &mut Frame, area: Rect, keys: Text<'static>) {
        let mut text = match &self.message {
            Some(Ok(message)) => Text::from(Line::from(format!(" {}", plain(message)).fg(moss()))),
            Some(Err(message)) => Text::from(Line::from(format!(" ✗ {message}").fg(clay()))),
            None => Text::from(Line::raw("")),
        };
        text.extend(keys);
        frame.render_widget(Paragraph::new(text), area);
    }

    fn draw_dialog(&self, frame: &mut Frame, body: Rect) {
        let name = self
            .current()
            .map_or(String::new(), |profile| profile.name.clone());
        let (title, line, hint, colour) = match &self.mode {
            Mode::Browse => return,
            Mode::ConfirmRemove => (
                format!(" Remove {name}? "),
                Line::from("It signs out and goes to the Trash."),
                "y remove   any other key keeps it",
                clay(),
            ),
            Mode::Type(field, text) => {
                let (title, hint, colour) = match field {
                    Field::Name => (
                        format!(" Rename {name} "),
                        "enter save   esc cancel",
                        hue(self.selected),
                    ),
                    Field::Base => (
                        format!(" Base folder of {name} "),
                        "enter save   esc cancel   empty for none",
                        hue(self.selected),
                    ),
                    Field::NewProfile => (
                        " New profile ".into(),
                        "enter name it and sign in   esc cancel",
                        STRAW,
                    ),
                };
                let typed = vec![Span::raw(tail(text, 50)), "▏".fg(tint(colour))];
                (title, Line::from(typed), hint, tint(colour))
            }
        };
        let area = centred(body, 60, 5);
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(colour))
            .padding(Padding::horizontal(1))
            .title(Line::from(title).bold());
        let text = vec![line, Line::raw(""), Line::from(hint.dim())];
        frame.render_widget(Clear, area);
        frame.render_widget(Paragraph::new(text).block(block), area);
    }

    /// A key and its word stay together when the line is too narrow.
    fn keys(&self, width: u16) -> Text<'static> {
        let mut lines = vec![Line::default()];
        let keys = self
            .key_list()
            .into_iter()
            .map(|pair| (pair, self.colour()));
        let common = COMMON_KEYS.into_iter().map(|pair| (pair, straw()));
        for ((key, what), colour) in keys.chain(common) {
            let pair = [
                format!(" {key}").fg(colour).bold(),
                format!(" {what}  ").dim(),
            ];
            let needed = pair.iter().map(Span::width).sum::<usize>();
            let line = lines.last().map_or(0, Line::width);
            if line > 0 && line + needed > width as usize {
                lines.push(Line::default());
            }
            if let Some(line) = lines.last_mut() {
                line.extend(pair);
            }
        }
        Text::from(lines)
    }

    fn key_list(&self) -> Vec<(&'static str, &'static str)> {
        let mut keys = Vec::new();
        if let Some(profile) = self.current() {
            keys.push(("enter", "open"));
            keys.push((
                "u",
                if self.is_told_here() {
                    "stop using here"
                } else {
                    "use here"
                },
            ));
            keys.push(("r", "rename"));
            if profile.kind != Kind::Own && !profile.is_default {
                keys.push(("s", "use everywhere else"));
            }
            if profile.kind != Kind::Usual {
                keys.push((
                    "l",
                    if profile.identity.signed_in {
                        "sign out"
                    } else {
                        "sign in"
                    },
                ));
                keys.extend([
                    ("b", "base"),
                    ("c", "confine"),
                    ("v", "update"),
                    ("d", "doctor"),
                ]);
            }
            if matches!(profile.kind, Kind::Made | Kind::Own) {
                keys.push(("x", "remove"));
            }
        }
        keys
    }
}

fn fact(label: &'static str, value: Span<'static>) -> Line<'static> {
    Line::from(vec![format!(" {label:<LABEL$}").dim(), value])
}

/// Text on a block of the profile's colour; brackets where there is none.
fn badge(text: &str, colour: Color) -> Span<'static> {
    match colour {
        Color::Reset => Span::raw(format!("[{text}]")),
        colour => Span::styled(
            format!(" {text} "),
            Style::new()
                .bg(colour)
                .fg(Color::Indexed(16))
                .add_modifier(Modifier::BOLD),
        ),
    }
}

/// A message made for the terminal, without its colours.
fn plain(message: &str) -> String {
    console::strip_ansi_codes(message).into_owned()
}

/// What is being typed stays in sight when it is longer than the dialog.
fn tail(text: &str, width: usize) -> String {
    let skip = text.chars().count().saturating_sub(width);
    text.chars().skip(skip).collect()
}

fn centred(area: Rect, width: u16, height: u16) -> Rect {
    let [row] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(area);
    let width = width.min(area.width.saturating_sub(2));
    let [place] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(row);
    place
}

/// `NO_COLOR` is the terminal owner's wish, and the marks read without it.
fn tint(code: u8) -> Color {
    if std::env::var_os("NO_COLOR").is_some_and(|value| !value.is_empty()) {
        Color::Reset
    } else {
        Color::Indexed(code)
    }
}

fn straw() -> Color {
    tint(STRAW)
}

fn moss() -> Color {
    tint(MOSS)
}

fn clay() -> Color {
    tint(CLAY)
}
