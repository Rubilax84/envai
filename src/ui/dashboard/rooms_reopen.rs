//! The line the new fact is typed in, over the rooms it was opened from.

use ratatui::crossterm::event::KeyCode;

use super::next::Next;
use super::press::edit;
use super::rooms_asked::RoomAsk;
use super::{Action, Mode, RoomsView};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reopening {
    /// The room it was asked of.
    pub(super) name: String,
    pub(super) fact: String,
    /// What one comes back to.
    pub(super) view: RoomsView,
}

impl Reopening {
    pub(super) fn new(name: &str, view: RoomsView) -> Self {
        Self {
            name: name.into(),
            fact: String::new(),
            view,
        }
    }

    /// It stays open until the answer: a fact that is refused, as an empty one
    /// is, can be put right.
    pub(super) fn press(mut self, key: KeyCode) -> Next {
        let mut action = None;
        match key {
            KeyCode::Esc => return Next::to(Mode::Rooms(self.view)).or_cleared(),
            KeyCode::Enter => {
                action = Some(Action::Room(RoomAsk::Reopen {
                    name: self.name.clone(),
                    fact: self.fact.clone(),
                }));
            }
            key => edit(&mut self.fact, key),
        }
        Next {
            action,
            ..Next::to(Mode::Reopen(self)).or_cleared()
        }
    }
}
