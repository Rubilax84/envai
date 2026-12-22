//! What a key asks of a room beside reading it (the decision that holds,
//! another look at it), and where the answer leaves the person. The rooms are
//! read and written by who runs the dashboard, never here.

use ratatui::crossterm::event::KeyCode;

use super::Mode;
use super::next::Next;
use super::rooms_decision::DecisionPage;
use super::rooms_reopen::Reopening;
use crate::core::room::view::opened;

/// Asked of the room of this name, or of the chain it is of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoomAsk {
    /// Answered with the text of `envai room decision`.
    Decision(String),
    /// Whether it can be reopened: asked before the person types why.
    CanReopen(String),
    /// Reopened for this fact; answered with the name of the review.
    Reopen { name: String, fact: String },
}

/// What `key` asks of the room `name`.
pub(super) fn asked(key: KeyCode, name: &str) -> Option<RoomAsk> {
    match key {
        KeyCode::Char('d') => Some(RoomAsk::Decision(name.into())),
        KeyCode::Char('o') => Some(RoomAsk::CanReopen(name.into())),
        _ => None,
    }
}

/// Where the answer leads from `mode`, in which it was asked. A refusal is
/// said there and changes nothing else: what was typed is still in it.
pub(super) fn answered(mode: Mode, asked: &RoomAsk, outcome: Result<String, String>) -> Next {
    let answer = match outcome {
        Ok(answer) => answer,
        Err(why) => return Next::to(mode).shown(Err(why)),
    };
    match (asked, mode) {
        (RoomAsk::Decision(name), Mode::Rooms(view)) => {
            Next::to(Mode::Decision(DecisionPage::new(name, &answer, view))).or_cleared()
        }
        (RoomAsk::CanReopen(name), Mode::Rooms(view)) => {
            Next::to(Mode::Reopen(Reopening::new(name, view))).or_cleared()
        }
        (RoomAsk::Reopen { name, .. }, Mode::Reopen(open)) => {
            Next::to(Mode::Rooms(open.view.on(&answer))).shown(Ok(opened(&answer, name)))
        }
        (_, mode) => Next::to(mode),
    }
}
