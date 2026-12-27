//! The quarantine, over the screen: what the watch moved away, each with
//! what was found in it, and what a person can do with it: put it back,
//! delete it for good, and show it in the file manager. The watch is turned
//! on and off from the settings, which ask the question of it kept here.
//! Each change asks first, and only `y` says yes.

use ratatui::crossterm::event::KeyCode;

use super::next::{Facts, Next};
use super::scroll::Scroll;
use super::{Action, Mode};
use crate::core::watch::quarantine::Manifest;

/// The key that opens it, said on the main screen.
pub const KEY: char = '!';

/// The watch as envai finds it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Watching {
    #[default]
    Off,
    On,
    /// Turned on by a person, then turned off or changed by something else.
    Outside,
}

/// One thing in the quarantine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    /// When it was moved, on the person's clock.
    pub when: String,
    pub manifest: Manifest,
}

/// The watch and what it moved, as last looked at.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shelf {
    pub watch: Watching,
    /// The last run's line of the log.
    pub last: Option<String>,
    pub items: Vec<Item>,
    pub left: crate::core::watch::sweep::Left,
}

impl Shelf {
    /// What the main screen says of it: nothing where all is well.
    pub fn hint(&self) -> Option<String> {
        match (self.watch, self.items.len()) {
            (Watching::Outside, _) => Some(format!(
                "the watch was turned off outside envai: press {KEY}"
            )),
            (_, 0) => None,
            (_, n) => Some(format!("{n} in quarantine: press {KEY}")),
        }
    }

    pub(super) fn item(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }
}

/// What a first run would do, as the question to turn the watch on says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirstRun {
    pub moves: usize,
    pub told: usize,
}

/// What is being asked. What is only being read stands as `None` until the
/// loop has read it, and a `y` before then is not taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ask {
    /// Put back; its files that changed since it was moved.
    Restore(String, Option<Vec<String>>),
    /// Its files changed: put back all the same?
    Again(String, Vec<String>),
    Forget(String),
    On(Option<Result<FirstRun, String>>),
    Off,
}

/// What the loop is to read before the question can be answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Due {
    FirstRun,
    Changed(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Quarantine {
    pub selected: usize,
    pub asking: Option<Ask>,
    /// How far what stands in front is scrolled: the page, or the question.
    pub(super) scroll: Scroll,
}

impl Quarantine {
    /// Asking whether to turn the watch the other way than it is.
    pub(super) fn turning(watch: Watching) -> Self {
        let ask = match watch {
            Watching::On => Ask::Off,
            Watching::Off | Watching::Outside => Ask::On(None),
        };
        Self {
            asking: Some(ask),
            ..Self::default()
        }
    }

    /// A key while only the question is there: with it gone nothing is left.
    pub(super) fn press_alone(self, key: KeyCode) -> Next {
        let Some(ask) = self.asking.clone() else {
            return Next::default();
        };
        if self.turns_a_page(key) {
            return Next::to(Mode::Watch(self));
        }
        let next = self.answer(ask, key);
        let mode = match next.mode {
            Mode::Quarantine(open) if open.asking.is_some() => Mode::Watch(open),
            _ => Mode::Browse,
        };
        Next { mode, ..next }
    }

    /// The item selected, where there is one.
    pub(super) fn current<'a>(&self, shelf: &'a Shelf) -> Option<&'a Item> {
        let last = shelf.items.len().saturating_sub(1);
        shelf.items.get(self.selected.min(last))
    }

    pub(super) fn press(self, facts: &Facts, key: KeyCode) -> Next {
        if self.turns_a_page(key) {
            return Next::to(Mode::Quarantine(self));
        }
        let shelf = &facts.seen.quarantine;
        match self.asking.clone() {
            Some(ask) => self.answer(ask, key),
            None => self.browse(shelf, key),
        }
    }

    /// Scrolls what stands in front, where `key` is for that: it is no answer
    /// to a question.
    fn turns_a_page(&self, key: KeyCode) -> bool {
        let turns = matches!(key, KeyCode::PageUp | KeyCode::PageDown);
        if turns {
            self.scroll.press(key);
        }
        turns
    }

    fn browse(mut self, shelf: &Shelf, key: KeyCode) -> Next {
        // What comes to stand in front is read from its beginning.
        self.scroll = Scroll::default();
        let id = self.current(shelf).map(|item| item.id.clone());
        let last = shelf.items.len().saturating_sub(1);
        match (key, id) {
            (KeyCode::Esc | KeyCode::Char('q'), _) => return Next::default().or_cleared(),
            (KeyCode::Up | KeyCode::Char('k'), _) => {
                self.selected = self.selected.min(last).saturating_sub(1);
            }
            (KeyCode::Down | KeyCode::Char('j'), _) => {
                self.selected = (self.selected + 1).min(last);
            }
            (KeyCode::Char('r'), Some(id)) => self.asking = Some(Ask::Restore(id, None)),
            (KeyCode::Char('x'), Some(id)) => self.asking = Some(Ask::Forget(id)),
            (KeyCode::Char('o'), Some(id)) => return self.stay(Action::Reveal(id)),
            _ => {}
        }
        Next::to(Mode::Quarantine(self))
    }

    /// Only `y` says yes; any other key, Esc too, takes the question back.
    fn answer(mut self, ask: Ask, key: KeyCode) -> Next {
        self.asking = None;
        self.scroll = Scroll::default();
        if key != KeyCode::Char('y') {
            return Next::to(Mode::Quarantine(self));
        }
        match ask {
            Ask::Restore(id, Some(changed)) if !changed.is_empty() => {
                self.asking = Some(Ask::Again(id, changed));
            }
            Ask::Restore(id, Some(_)) | Ask::Again(id, _) => {
                return self.stay(Action::Restore(id));
            }
            Ask::Forget(id) => return self.stay(Action::Forget(id)),
            Ask::On(Some(Ok(_))) => return self.stay(Action::Watch(true)),
            Ask::Off => return self.stay(Action::Watch(false)),
            // Not read yet, or it could not be: there is nothing to say yes to.
            waiting @ (Ask::Restore(_, None) | Ask::On(_)) => self.asking = Some(waiting),
        }
        Next::to(Mode::Quarantine(self))
    }

    /// The action done, with the quarantine still open.
    fn stay(self, action: Action) -> Next {
        Next {
            action: Some(action),
            ..Next::to(Mode::Quarantine(self))
        }
    }
}

impl Quarantine {
    /// What the open question waits to be read.
    pub fn due(&self) -> Option<Due> {
        match &self.asking {
            Some(Ask::On(None)) => Some(Due::FirstRun),
            Some(Ask::Restore(id, None)) => Some(Due::Changed(id.clone())),
            _ => None,
        }
    }

    pub fn show_first_run(&mut self, first_run: Result<FirstRun, String>) {
        if self.asking == Some(Ask::On(None)) {
            self.asking = Some(Ask::On(Some(first_run)));
        }
    }

    pub fn show_changed(&mut self, id: &str, changed: Vec<String>) {
        if let Some(Ask::Restore(asked, found @ None)) = &mut self.asking
            && asked == id
        {
            *found = Some(changed);
        }
    }
}
