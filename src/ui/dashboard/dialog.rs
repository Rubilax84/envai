//! What stands over the screen: a field to type in, or a question.

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph, Wrap};

use super::view::{clay, straw, tail};
use super::{Dashboard, Field, Mode, Question, picker_view};

const WIDTH: u16 = 60;
const HEIGHT: u16 = 5;
/// The borders, the padding and the cursor.
const AROUND_TEXT: u16 = 5;

impl Dashboard {
    pub(super) fn draw_dialog(&self, frame: &mut Frame, body: Rect) {
        let name = self
            .current()
            .map_or(String::new(), |profile| profile.name.clone());
        let area = centred(body, WIDTH, HEIGHT);
        let (title, line, hint, colour) = match &self.mode {
            Mode::Browse => return,
            Mode::Pick(picker) => {
                let around = self.around(&name);
                return picker_view::draw(picker, &around, frame, body);
            }
            Mode::Confirm(question) => {
                let (title, means, hint) = asked(*question, &name);
                (title, Line::from(means), hint, clay())
            }
            Mode::Type(field, text) => {
                let (title, hint) = wanted(*field, &name);
                let colour = match field {
                    Field::NewProfile => straw(),
                    Field::Name | Field::Base | Field::Sites | Field::Servers => self.colour(),
                };
                let room = area.width.saturating_sub(AROUND_TEXT);
                let typed = vec![Span::raw(tail(text, room.into())), "▏".fg(colour)];
                (title, Line::from(typed), hint, colour)
            }
        };
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(colour))
            .padding(Padding::horizontal(1))
            .title(Line::from(title).bold());
        let room = area.width.saturating_sub(AROUND_TEXT - 1);
        let mut text = vec![line, Line::raw(""), Line::from(hint.dim())];
        if hint.chars().count() > room.into() {
            text.remove(1);
        }
        frame.render_widget(Clear, area);
        frame.render_widget(
            Paragraph::new(text).wrap(Wrap { trim: true }).block(block),
            area,
        );
    }
}

impl Dashboard {
    fn around<'a>(&'a self, name: &'a str) -> picker_view::Around<'a> {
        let record = self.current().and_then(|profile| profile.record.as_ref());
        picker_view::Around {
            name,
            colour: self.colour(),
            here: &self.here.dir,
            home: &self.home,
            confined: record.is_some_and(|record| record.config.confine),
        }
    }
}

fn asked(question: Question, name: &str) -> (String, &'static str, &'static str) {
    match question {
        Question::SignOut => (
            format!(" Sign out of {name}? "),
            "To use it again you will have to sign in.",
            "y sign out   any other key cancels",
        ),
        Question::Remove => (
            format!(" Remove {name}? "),
            "It signs out and goes to the Trash.",
            "y remove   any other key cancels",
        ),
    }
}

fn wanted(field: Field, name: &str) -> (String, &'static str) {
    match field {
        Field::Name => (format!(" Rename {name} "), "enter save   esc cancel"),
        Field::Base => (
            format!(" Base of {name}: shared skills and rules "),
            "enter save   esc cancel   empty for none",
        ),
        Field::Sites => (
            format!(" Sites of {name} while confined "),
            "enter save   esc cancel   any, none or *.npmjs.org,…",
        ),
        Field::Servers => (
            format!(" MCP servers of {name} while confined "),
            "enter save   esc cancel   any, none or their names",
        ),
        Field::NewProfile => (
            " Name of the new profile ".into(),
            "enter make it and sign in   esc cancel",
        ),
    }
}

pub(super) fn centred(area: Rect, width: u16, height: u16) -> Rect {
    let [row] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(area);
    let width = width.min(area.width.saturating_sub(2));
    let [place] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(row);
    place
}
