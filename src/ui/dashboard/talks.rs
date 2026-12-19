//! The conversations a profile had, to go on with one.

use std::path::Path;
use std::time::SystemTime;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use super::next::{Facts, Next};
use super::panel::{Panel, bar};
use super::view::{label, moss, straw, tail};
use super::{Action, Mode};
use crate::core::fsutil::tilde;
use crate::core::sessions::Session;
use crate::core::talks::{HISTORY, Talk, recent};
use crate::ui::ago::since;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Talks {
    list: Vec<Known>,
    selected: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Known {
    talk: Talk,
    state: State,
}

/// Can it be gone on with?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Closed,
    Open,
    /// Its folder is not there any more.
    Stranded,
}

/// What a key came to.
enum Told {
    Going(Talks),
    Chosen(Talk),
    /// The chosen one cannot be gone on with, and why.
    Not(Talks, &'static str),
    Dropped,
}

impl Talks {
    /// None where there were none.
    fn of(talks: Vec<Talk>, live: &[Session]) -> Option<Self> {
        let state = |talk: &Talk| match live.iter().any(|session| session.id == talk.id) {
            true => State::Open,
            false if talk.folder.is_dir() => State::Closed,
            false => State::Stranded,
        };
        let known = |talk| Known {
            state: state(&talk),
            talk,
        };
        let list: Vec<_> = talks.into_iter().map(known).collect();
        (!list.is_empty()).then_some(Self { list, selected: 0 })
    }

    fn press(mut self, key: KeyCode) -> Told {
        match key {
            KeyCode::Esc | KeyCode::Char('q') => return Told::Dropped,
            KeyCode::Enter => {
                let known = &self.list[self.selected];
                return match known.state {
                    State::Closed => Told::Chosen(known.talk.clone()),
                    State::Open => Told::Not(self, "It is open already, in another window"),
                    State::Stranded => Told::Not(self, "The folder it was in is gone"),
                };
            }
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(self.list.len() - 1);
            }
            _ => {}
        }
        Told::Going(self)
    }

    pub(super) fn draw(&self, around: &Around, frame: &mut Frame, body: Rect) {
        let panel = Panel {
            title: format!(" Conversations of {} ", around.name),
            colour: around.colour,
            head: Vec::new(),
            each: 2,
            rows: self.list.len(),
            selected: self.selected,
        };
        panel.draw(frame, body, |n, width| self.row(n, around, width));
    }

    fn row(&self, n: usize, around: &Around, width: usize) -> Vec<Line<'static>> {
        let Known { talk, state } = &self.list[n];
        let selected = n == self.selected;
        let bar = || bar(selected, around.colour);
        let title = Span::raw(head(&talk.title, width.saturating_sub(4)));
        let title = match selected {
            true => title.bold(),
            false => title,
        };
        let when = format!("  {} ago  ", since(talk.when, around.now));
        let state = match state {
            State::Closed => Span::raw(""),
            State::Open => "  open now".fg(moss()),
            State::Stranded => "  the folder is gone".fg(straw()),
        };
        let taken = 2 + when.chars().count() + state.width();
        let place = tilde(&talk.folder, around.home);
        let place = tail(&place, width.saturating_sub(taken));
        vec![
            Line::from(vec![bar(), Span::raw("  "), title]),
            Line::from(vec![bar(), when.fg(label()), place.fg(label()), state]),
        ]
    }
}

/// The selected profile's conversations, or word that it had none.
pub(super) fn looking_back(facts: &Facts, home: &Path) -> Next {
    let talks = if facts.rows.current().is_some_and(|p| p.agent.is_claude()) {
        recent(home, HISTORY)
    } else {
        facts.seen.recent.get(home).cloned().unwrap_or_default()
    };
    match Talks::of(talks, facts.seen.running(home)) {
        Some(talks) => Next::to(Mode::Talk(talks)),
        None => Next::default().shown(Ok("It has no conversations to go on with".into())),
    }
}

pub(super) fn talk(facts: &Facts, talks: Talks, key: KeyCode) -> Next {
    let next = match talks.press(key) {
        Told::Going(talks) => Next::to(Mode::Talk(talks)),
        Told::Not(talks, why) => Next::to(Mode::Talk(talks)).shown(Err(why.into())),
        Told::Chosen(talk) => match facts.rows.current() {
            Some(profile) => Next::act(Action::Resume(profile.home.clone(), talk)),
            None => Next::default(),
        },
        Told::Dropped => Next::default(),
    };
    next.or_cleared()
}

pub(super) struct Around<'a> {
    pub name: &'a str,
    pub colour: Color,
    pub home: &'a Path,
    pub now: SystemTime,
}

/// The beginning of a title says more than its end.
pub(super) fn head(text: &str, width: usize) -> String {
    match text.chars().count() > width {
        true => text
            .chars()
            .take(width.saturating_sub(1))
            .chain(['…'])
            .collect(),
        false => text.into(),
    }
}
