//! What stands over the screen: a field to type in, or a question.

use std::path::Path;

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Padding, Paragraph, Wrap};

use super::fit::tail;
use super::footer::{self, Pair};
use super::panel::centred;
use super::screen::Screen;
use super::{
    Field, Mode, Question, all_keys, board, groups, offer, options, picker_view, quarantine_view,
    settings_view, talks_view, usage,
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

pub(super) fn draw(screen: &Screen, frame: &mut Frame, body: Rect) {
    let current = screen.rows.current();
    let name = current.map_or(String::new(), |profile| profile.name.clone());
    let width = centred(body, WIDTH, HEIGHT).width;
    let hints = |pairs: &[Pair]| footer::hints(pairs, footer::BETWEEN, screen.look);
    let (title, line, hint, colour) = match &screen.mode {
        Mode::Browse => return,
        Mode::Details(page) => return page.draw(screen, frame, body),
        Mode::Pick(picker) => {
            let around = around(screen, &name);
            return picker_view::draw(picker, &around, frame, body);
        }
        Mode::Talk(list) => {
            let around = talks_view::Around {
                name: &name,
                colour: screen.colour(),
                look: screen.look,
                home: screen.home,
                now: screen.seen.now,
            };
            return list.draw(&around, frame, body);
        }
        Mode::Rooms(view) => return view.draw(screen.seen, screen.look, frame, body),
        Mode::Decision(page) => return page.draw(&screen.look.paint, frame, body),
        Mode::Reopen(open) => {
            open.view.draw(screen.seen, screen.look, frame, body);
            super::shade::behind(frame.buffer_mut(), body, &screen.look.paint);
            let colour = screen.look.paint.hue(0);
            (
                format!(" Reopen {}: what is new ", open.name),
                typed(&printable(&open.fact), width, colour),
                hints(&REOPEN),
                colour,
            )
        }
        Mode::Usage(first) => return usage::draw(*first, screen, frame, body),
        Mode::Keys(open) => return all_keys::draw(open, screen, frame, body),
        Mode::Board(board) => return board::draw(board, screen, frame, body),
        Mode::Quarantine(open) => return around_quarantine(screen).draw(open, frame, body),
        Mode::Watch(open) => return around_quarantine(screen).draw_alone(open, frame, body),
        Mode::Settings(open) => return settings_view::draw(open, screen, frame, body),
        Mode::Groups(listed) => {
            let around = groups::Around {
                name: &name,
                colour: screen.colour(),
                home: screen.home,
                confined: around(screen, &name).confined,
            };
            return groups::draw(listed, &around, screen, frame, body);
        }
        Mode::Skins(open) => return open.draw(frame, body),
        Mode::Offer(offered) => {
            return offer::draw(offered, &screen.seen.codeglance, screen.look, frame, body);
        }
        Mode::Confirm(question) => {
            let (title, means, hint) = asked(question, &name, current, screen.home);
            let hint = hints(&[hint, ("any other key", "cancels")]);
            (title, Line::from(means), hint, screen.look.paint.clay())
        }
        Mode::Type(field, text) => {
            let (title, hint) = wanted(*field, &name);
            let colour = match field {
                Field::NewProfile => screen.look.paint.accent(),
                Field::Name | Field::NewGroup | Field::Option(_) => screen.colour(),
            };
            let text = match field {
                Field::Option(key) => &options::on_screen(*key, text),
                Field::Name | Field::NewProfile | Field::NewGroup => text,
            };
            let mut hint = hints(&hint);
            if let Field::Option(key) = field {
                let may_be = format!("{}{}", footer::BETWEEN, options::hint(*key));
                hint.push_span(may_be.fg(screen.look.paint.label()));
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
    super::view::clear(frame, area, &screen.look.paint);
    frame.render_widget(text.block(block), area);
}

fn around_quarantine<'a>(screen: &Screen<'a>) -> quarantine_view::Around<'a> {
    quarantine_view::Around {
        shelf: &screen.seen.quarantine,
        profiles: &screen.rows.profiles,
        home: screen.home,
        look: screen.look,
        now: screen.seen.now,
    }
}

fn around<'a>(screen: &Screen<'a>, name: &'a str) -> picker_view::Around<'a> {
    let record = screen
        .rows
        .current()
        .and_then(|profile| profile.record.as_ref());
    picker_view::Around {
        name,
        colour: screen.colour(),
        look: screen.look,
        here: &screen.rows.here.dir,
        home: screen.home,
        confined: record.is_some_and(|record| record.config.confine),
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
