//! What stands over the screen: a field to type in, or a question.

use std::path::Path;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Padding, Paragraph, Wrap};

use super::footer::{self, Pair};
use super::panel::centred;
use super::screen::Screen;
use super::view::tail;
use super::{
    Field, Mode, Question, all_keys, groups, offer, options, picker_view, quarantine_view,
    settings_view, talks,
};
use crate::core::fsutil::tilde;
use crate::core::profile::{Kind, Profile};
use crate::core::text::printable;

const SAVE: Pair = ("enter", "save");
const CANCEL: Pair = ("esc", "cancel");
const REOPEN: [Pair; 2] = [("enter", "open the review"), CANCEL];
const WIDTH: u16 = 60;
/// The least it takes; a longer question takes what it needs.
const HEIGHT: u16 = 5;
const BORDERS: u16 = 2;
/// The borders, the padding and the cursor.
const AROUND_TEXT: u16 = 5;

impl Screen<'_> {
    pub(super) fn draw_dialog(&self, frame: &mut Frame, body: Rect) {
        let current = self.rows.current();
        let name = current.map_or(String::new(), |profile| profile.name.clone());
        let width = centred(body, WIDTH, HEIGHT).width;
        let hints = |pairs: &[Pair]| footer::hints(pairs, footer::BETWEEN, self.look);
        let (title, line, hint, colour) = match &self.mode {
            Mode::Browse => return,
            Mode::Details(page) => return page.draw(self, frame, body),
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
            Mode::Rooms(view) => return view.draw(self.seen, self.look, frame, body),
            Mode::Decision(page) => return page.draw(&self.look.paint, frame, body),
            Mode::Reopen(open) => {
                open.view.draw(self.seen, self.look, frame, body);
                super::shade::behind(frame.buffer_mut(), body, &self.look.paint);
                let colour = self.look.paint.hue(0);
                (
                    format!(" Reopen {}: what is new ", open.name),
                    typed(&printable(&open.fact), width, colour),
                    hints(&REOPEN),
                    colour,
                )
            }
            Mode::Usage(first) => return self.draw_usage(*first, frame, body),
            Mode::Keys(open) => return all_keys::draw(open, self, frame, body),
            Mode::Board(board) => return self.draw_board(board, frame, body),
            Mode::Quarantine(open) => return self.around_quarantine().draw(open, frame, body),
            Mode::Watch(open) => return self.around_quarantine().draw_alone(open, frame, body),
            Mode::Settings(open) => return settings_view::draw(open, self, frame, body),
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
                return offer::draw(offered, &self.seen.codeglance, self.look, frame, body);
            }
            Mode::Confirm(question) => {
                let (title, means, hint) = asked(question, &name, current, self.home);
                let hint = hints(&[hint, ("any other key", "cancels")]);
                (title, Line::from(means), hint, self.look.paint.clay())
            }
            Mode::Type(field, text) => {
                let (title, hint) = wanted(*field, &name);
                let colour = match field {
                    Field::NewProfile => self.look.paint.accent(),
                    Field::Name | Field::NewGroup | Field::Option(_) => self.colour(),
                };
                let text = match field {
                    Field::Option(key) => &options::on_screen(*key, text),
                    Field::Name | Field::NewProfile | Field::NewGroup => text,
                };
                let mut hint = hints(&hint);
                if let Field::Option(key) = field {
                    let may_be = format!("{}{}", footer::BETWEEN, options::hint(*key));
                    hint.push_span(may_be.fg(self.look.paint.label()));
                }
                (title, typed(text, width, colour), hint, colour)
            }
        };
        let block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(colour))
            .padding(Padding::horizontal(1))
            .title(Line::from(title).bold());
        let room = width.saturating_sub(AROUND_TEXT - 1);
        let is_long = line.width() > room.into() || hint.width() > room.into();
        let mut text = vec![line, Line::raw(""), hint];
        if is_long {
            text.remove(1);
        }
        let text = Paragraph::new(text).wrap(Wrap { trim: true });
        let lines = u16::try_from(text.line_count(room)).unwrap_or(u16::MAX);
        let height = HEIGHT.max(lines.saturating_add(BORDERS)).min(body.height);
        let area = centred(body, WIDTH, height);
        super::view::clear(frame, area, &self.look.paint);
        frame.render_widget(text.block(block), area);
    }
}

impl Screen<'_> {
    fn around_quarantine(&self) -> quarantine_view::Around<'_> {
        quarantine_view::Around {
            shelf: &self.seen.quarantine,
            profiles: &self.rows.profiles,
            home: self.home,
            look: self.look,
        }
    }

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

/// The end of `text`, which is being typed, in a dialog of this width.
fn typed(text: &str, width: u16, colour: Color) -> Line<'static> {
    let room = width.saturating_sub(AROUND_TEXT);
    Line::from(vec![Span::raw(tail(text, room.into())), "▏".fg(colour)])
}

fn asked(
    question: &Question,
    name: &str,
    profile: Option<&Profile>,
    home: &Path,
) -> (String, String, Pair<'static>) {
    match question {
        Question::SignOut => (
            format!(" Sign out of {name}? "),
            "To use it again you will have to sign in.".into(),
            ("y", "sign out"),
        ),
        Question::Remove => {
            let means = match profile.filter(|p| p.kind == Kind::Found) {
                Some(profile) => format!(
                    "envai did not make {}. It signs out and goes to the Trash.",
                    tilde(&profile.home, home)
                ),
                None => "It signs out and goes to the Trash.".into(),
            };
            (format!(" Remove {name}? "), means, ("y", "remove"))
        }
        Question::Ungroup(group) => (
            format!(" Forget the group {group}? "),
            "Sessions no longer get its folders. The folders stay.".into(),
            ("y", "forget"),
        ),
        Question::Set(key, value, means) => (
            options::asked(*key, value, name),
            (*means).into(),
            ("y", "yes"),
        ),
    }
}

fn wanted(field: Field, name: &str) -> (String, Vec<Pair<'static>>) {
    match field {
        Field::Name => (format!(" Rename {name} "), vec![SAVE, CANCEL]),
        Field::Option(key) => {
            let title = format!(" {} of {name} ", key.name());
            (title, vec![SAVE, CANCEL])
        }
        Field::NewGroup => (
            format!(" Name of the new group of {name} "),
            vec![("enter", "choose its folders"), CANCEL],
        ),
        Field::NewProfile => (
            " Name of the new profile ".into(),
            vec![("enter", "make it and sign in"), CANCEL],
        ),
    }
}
