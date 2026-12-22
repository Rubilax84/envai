//! What stands over the screen: a field to type in, or a question.

use std::path::Path;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Padding, Paragraph, Wrap};

use super::panel::centred;
use super::screen::Screen;
use super::view::tail;
use super::{Field, Mode, Question, groups, offer, picker_view, quarantine_view, talks};
use crate::core::fsutil::tilde;
use crate::core::profile::{Kind, Profile};

const WIDTH: u16 = 60;
const HEIGHT: u16 = 5;
/// The borders, the padding and the cursor.
const AROUND_TEXT: u16 = 5;

impl Screen<'_> {
    pub(super) fn draw_dialog(&self, frame: &mut Frame, body: Rect) {
        let current = self.rows.current();
        let name = current.map_or(String::new(), |profile| profile.name.clone());
        let area = centred(body, WIDTH, HEIGHT);
        let (title, line, hint, colour) = match &self.mode {
            Mode::Browse => return,
            Mode::Pick(picker) => {
                let around = self.around(&name);
                return picker_view::draw(picker, &around, frame, body);
            }
            Mode::Talk(list) => {
                let around = talks::Around {
                    name: &name,
                    colour: self.colour(),
                    look: self.look,
                    home: self.home,
                    now: self.seen.now,
                };
                return list.draw(&around, frame, body);
            }
            Mode::Rooms(view) => return view.draw(self.seen, &self.look.paint, frame, body),
            Mode::Usage(first) => return self.draw_usage(*first, frame, body),
            Mode::Board(board) => return self.draw_board(board, frame, body),
            Mode::Quarantine(open) => {
                let around = quarantine_view::Around {
                    shelf: &self.seen.quarantine,
                    profiles: &self.rows.profiles,
                    home: self.home,
                    paint: &self.look.paint,
                };
                return around.draw(open, frame, body);
            }
            Mode::Groups(listed) => {
                let around = groups::Around {
                    name: &name,
                    colour: self.colour(),
                    home: self.home,
                    confined: self.around(&name).confined,
                };
                return self.draw_groups(listed, &around, frame, body);
            }
            Mode::Skins(open) => return open.draw(frame, body),
            Mode::Offer(offered) => {
                return offer::draw(
                    offered,
                    &self.seen.codeglance,
                    &self.look.paint,
                    frame,
                    body,
                );
            }
            Mode::Confirm(question) => {
                let (title, means, hint) = asked(question, &name, current, self.home);
                (title, Line::from(means), hint, self.look.paint.clay())
            }
            Mode::Type(field, text) => {
                let (title, hint) = wanted(*field, &name);
                let colour = match field {
                    Field::NewProfile => self.look.paint.accent(),
                    Field::Name | Field::Base | Field::Sites | Field::Servers | Field::NewGroup => {
                        self.colour()
                    }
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
        let is_long = line.width() > room.into() || hint.chars().count() > room.into();
        let mut text = vec![
            line,
            Line::raw(""),
            Line::from(hint.fg(self.look.paint.label())),
        ];
        if is_long {
            text.remove(1);
        }
        super::view::clear(frame, area, &self.look.paint);
        frame.render_widget(
            Paragraph::new(text).wrap(Wrap { trim: true }).block(block),
            area,
        );
    }
}

impl Screen<'_> {
    fn around<'a>(&'a self, name: &'a str) -> picker_view::Around<'a> {
        let record = self
            .rows
            .current()
            .and_then(|profile| profile.record.as_ref());
        picker_view::Around {
            name,
            colour: self.colour(),
            look: self.look,
            here: &self.rows.here.dir,
            home: self.home,
            confined: record.is_some_and(|record| record.config.confine),
        }
    }
}

fn asked(
    question: &Question,
    name: &str,
    profile: Option<&Profile>,
    home: &Path,
) -> (String, String, &'static str) {
    match question {
        Question::SignOut => (
            format!(" Sign out of {name}? "),
            "To use it again you will have to sign in.".into(),
            "y sign out   any other key cancels",
        ),
        Question::Remove => {
            let means = match profile.filter(|p| p.kind == Kind::Found) {
                Some(profile) => format!(
                    "envai did not make {}. It signs out and goes to the Trash.",
                    tilde(&profile.home, home)
                ),
                None => "It signs out and goes to the Trash.".into(),
            };
            (
                format!(" Remove {name}? "),
                means,
                "y remove   any other key cancels",
            )
        }
        Question::Ungroup(group) => (
            format!(" Forget the group {group}? "),
            "Sessions no longer get its folders. The folders stay.".into(),
            "y forget   any other key cancels",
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
            format!(" MCP servers of {name} "),
            "enter save   esc cancel   any, none or their names",
        ),
        Field::NewGroup => (
            format!(" Name of the new group of {name} "),
            "enter choose its folders   esc cancel",
        ),
        Field::NewProfile => (
            " Name of the new profile ".into(),
            "enter make it and sign in   esc cancel",
        ),
    }
}
