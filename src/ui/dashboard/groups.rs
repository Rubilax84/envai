//! The groups of folders a profile has: a list to change one in.

use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use super::panel::{Panel, bar};
use super::picker::Picker;
use super::view::{straw, tail};
use super::{Action, Dashboard, Field, Mode, Question};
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

impl Dashboard {
    fn groups(&self) -> Groups {
        let record = self
            .rows
            .current()
            .and_then(|profile| profile.record.as_ref());
        record.map_or(Groups::new(), |record| record.config.groups.clone())
    }

    /// The first one is asked for at once.
    pub(super) fn list_groups(&mut self) {
        self.mode = match Listed::of(&self.groups()) {
            Some(listed) => Mode::Groups(listed),
            None => Mode::Type(Field::NewGroup, String::new()),
        };
    }

    pub(super) fn in_groups(&mut self, mut listed: Listed, key: KeyCode) {
        self.message = None;
        match key {
            KeyCode::Esc | KeyCode::Char('q') => return,
            KeyCode::Char('n') => return self.mode = Mode::Type(Field::NewGroup, String::new()),
            KeyCode::Char('x') => {
                let name = listed.name().to_owned();
                return self.mode = Mode::Confirm(Question::Ungroup(name));
            }
            KeyCode::Enter => return self.pick_for(listed.name()),
            KeyCode::Up | KeyCode::Char('k') => listed.selected = listed.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                listed.selected = (listed.selected + 1).min(listed.names.len() - 1);
            }
            _ => {}
        }
        self.mode = Mode::Groups(listed);
    }

    /// A name that will not do is there to be put right.
    pub(super) fn name_group(&mut self, name: String) {
        match checked_name(&name) {
            Ok(_) => self.pick_for(&name),
            Err(error) => {
                self.message = Some(Err(error.to_string()));
                self.mode = Mode::Type(Field::NewGroup, name);
            }
        }
    }

    /// Back from one of them, on it still.
    pub(super) fn back_to_groups(&mut self, name: &str) {
        if let Some(mut listed) = Listed::of(&self.groups()) {
            let at = listed.names.iter().position(|one| one == name);
            listed.selected = at.unwrap_or(0);
            self.mode = Mode::Groups(listed);
        }
    }

    fn pick_for(&mut self, name: &str) {
        let folders = self.groups().remove(name).unwrap_or_default();
        let picker = Picker::new(folders, &self.rows.here.dir, &self.home);
        self.mode = Mode::Pick(picker.of_group(name));
    }

    /// One that would count nowhere is not kept.
    pub(super) fn keep_group(&mut self, picker: Picker, name: String) -> Option<Action> {
        match groups::checked(picker.folders.clone()) {
            Ok(folders) => {
                let home = self.rows.current()?.home.clone();
                Some(Action::Group(home, name, folders))
            }
            Err(_) => {
                self.message = Some(Err("Give it a folder to edit: press space on one".into()));
                self.mode = Mode::Pick(picker);
                None
            }
        }
    }

    pub(super) fn draw_groups(
        &self,
        listed: &Listed,
        around: &Around,
        frame: &mut Frame,
        body: Rect,
    ) {
        let off = match around.confined {
            true => Vec::new(),
            false => vec![Line::from(" confine is off: all is open".fg(straw()))],
        };
        let groups = self.groups();
        let panel = Panel {
            title: format!(" Groups of {} ", around.name),
            colour: around.colour,
            head: off,
            each: 2,
            rows: listed.names.len(),
            selected: listed.selected,
        };
        panel.draw(frame, body, |n, width| {
            let name = &listed.names[n];
            let selected = n == listed.selected;
            let bar = || bar(selected, around.colour);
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
            let below = tail(&all.join(", "), width.saturating_sub(4));
            vec![
                Line::from(vec![bar(), Span::raw("  "), shown]),
                Line::from(vec![bar(), Span::raw("  "), below.dim()]),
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
