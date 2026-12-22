//! The groups of folders a profile has: a list to change one in.

use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use super::next::{Facts, Next};
use super::panel::{Panel, bar};
use super::picker::Picker;
use super::screen::Screen;
use super::view::tail;
use super::{Action, Field, Mode, Question};
use crate::core::fsutil::tilde;
use crate::core::groups::{self, Groups, checked_name};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    names: Vec<String>,
    selected: usize,
}

impl Listed {
    /// None where there are none.
    fn of(groups: &Groups) -> Option<Self> {
        let names: Vec<_> = groups.keys().cloned().collect();
        (!names.is_empty()).then_some(Self { names, selected: 0 })
    }

    fn name(&self) -> &str {
        &self.names[self.selected]
    }
}

impl Listed {
    pub(super) fn press(mut self, facts: &Facts, key: KeyCode) -> Next {
        let next = match key {
            KeyCode::Esc | KeyCode::Char('q') => Next::default(),
            KeyCode::Char('n') => Next::to(Mode::Type(Field::NewGroup, String::new())),
            KeyCode::Char('x') => {
                Next::to(Mode::Confirm(Question::Ungroup(self.name().to_owned())))
            }
            KeyCode::Enter => pick_for(facts, self.name()),
            KeyCode::Up | KeyCode::Char('k') => {
                self.selected = self.selected.saturating_sub(1);
                Next::to(Mode::Groups(self))
            }
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(self.names.len() - 1);
                Next::to(Mode::Groups(self))
            }
            _ => Next::to(Mode::Groups(self)),
        };
        next.or_cleared()
    }
}

/// The groups of the selected profile; with none, the first is asked for at once.
pub(super) fn listing(facts: &Facts) -> Next {
    Next::to(match Listed::of(&facts.rows.groups()) {
        Some(listed) => Mode::Groups(listed),
        None => Mode::Type(Field::NewGroup, String::new()),
    })
}

/// A name that will not do is there to be put right.
pub(super) fn naming(facts: &Facts, name: String) -> Next {
    match checked_name(&name) {
        Ok(_) => pick_for(facts, &name),
        Err(error) => Next::to(Mode::Type(Field::NewGroup, name)).shown(Err(error.to_string())),
    }
}

/// Back from one of them, on it still.
pub(super) fn back_to(facts: &Facts, name: &str) -> Next {
    match Listed::of(&facts.rows.groups()) {
        Some(mut listed) => {
            let at = listed.names.iter().position(|one| one == name);
            listed.selected = at.unwrap_or(0);
            Next::to(Mode::Groups(listed))
        }
        None => Next::default(),
    }
}

fn pick_for(facts: &Facts, name: &str) -> Next {
    let folders = facts.rows.groups().remove(name).unwrap_or_default();
    let picker = Picker::new(folders, &facts.rows.here.dir, facts.home);
    Next::to(Mode::Pick(picker.of_group(name)))
}

/// One that would count nowhere is not kept.
pub(super) fn keep(facts: &Facts, picker: Picker, name: String) -> Next {
    match groups::checked(picker.folders.clone()) {
        Ok(folders) => match facts.rows.current() {
            Some(profile) => Next::act(Action::Group(profile.home.clone(), name, folders)),
            None => Next::default(),
        },
        Err(_) => Next::to(Mode::Pick(picker))
            .shown(Err("Give it a folder to edit: press space on one".into())),
    }
}

impl Screen<'_> {
    pub(super) fn draw_groups(
        &self,
        listed: &Listed,
        around: &Around,
        frame: &mut Frame,
        body: Rect,
    ) {
        let off = match around.confined {
            true => Vec::new(),
            false => vec![Line::from(
                " confine is off: all is open".fg(self.look.paint.straw()),
            )],
        };
        let groups = self.rows.groups();
        let panel = Panel {
            title: format!(" Groups of {} ", around.name),
            colour: around.colour,
            paint: &self.look.paint,
            width: super::panel::WIDTH,
            head: off,
            each: 2,
            rows: listed.names.len(),
            selected: listed.selected,
        };
        panel.draw(frame, body, |n, width| {
            let name = &listed.names[n];
            let selected = n == listed.selected;
            let bar = || bar(selected, around.colour, self.look);
            let shown = Span::raw(name.clone());
            let shown = match selected {
                true => shown.bold(),
                false => shown,
            };
            let folders = groups.get(name).cloned().unwrap_or_default();
            let list = |dirs: &[PathBuf], note: &str| -> Vec<_> {
                let names = dirs.iter().map(|dir| tilde(dir, around.home));
                names.map(|name| format!("{name}{note}")).collect()
            };
            let all = [list(&folders.edit, ""), list(&folders.read, " (read)")].concat();
            let below = tail(&all.join(", "), width.saturating_sub(bar().width() + 3));
            vec![
                Line::from(vec![bar(), Span::raw("  "), shown]),
                Line::from(vec![
                    bar(),
                    Span::raw("  "),
                    below.fg(self.look.paint.label()),
                ]),
            ]
        });
    }
}

pub(super) struct Around<'a> {
    pub name: &'a str,
    pub colour: Color,
    pub home: &'a Path,
    pub confined: bool,
}
