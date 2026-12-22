//! What a key does, in each mode, and what the answer to an action leaves
//! on the screen. The keys along the bottom say the same in `keys`.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::board::Board;
use super::next::{Facts, Next, Said};
use super::offer::Offer;
use super::picker::{Picked, Picker};
use super::skin_picker::{self, SkinPicker};
use super::{
    Action, Dashboard, Field, Mode, Quarantine, Question, absent, groups, profile_keys, quarantine,
    talks,
};

/// Lines a page key moves the details by.
const PAGE: u16 = 5;

impl Dashboard {
    /// What was typed is not lost with the action: it is there to be put right.
    pub fn answer(&mut self, action: &Action, outcome: Result<String, String>) {
        // One that could not be kept is still worn until envai closes.
        if let Action::Wear(skin) = action {
            self.wear(self.look.wearing(skin));
        }
        if outcome.is_err() {
            self.mode = match action {
                Action::Rename(_, text) => Mode::Type(Field::Name, text.clone()),
                Action::Base(_, text) => Mode::Type(Field::Base, text.clone()),
                Action::Sites(_, text) => Mode::Type(Field::Sites, text.clone()),
                Action::Servers(_, text) => Mode::Type(Field::Servers, text.clone()),
                Action::Group(_, name, folders) => {
                    let picker = Picker::new(folders.clone(), &self.rows.here.dir, &self.home);
                    Mode::Pick(picker.of_group(name))
                }
                Action::Restore(_) | Action::Forget(_) | Action::Reveal(_) | Action::Watch(_) => {
                    std::mem::take(&mut self.mode)
                }
                _ => Mode::Browse,
            };
        }
        self.message = Some(outcome);
    }

    /// A key as the terminal sends it. Held with Control it means nothing
    /// here: the only way out is `q`, never a Ctrl-C or an Esc too many.
    pub fn hear(&mut self, key: KeyEvent) -> Option<Action> {
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            return None;
        }
        self.press(key.code)
    }

    pub fn press(&mut self, key: KeyCode) -> Option<Action> {
        let in_rooms = matches!(self.mode, Mode::Rooms(_));
        let next = match std::mem::take(&mut self.mode) {
            Mode::Browse => return self.browse(key),
            mode => step(&Facts::of(self), mode, key),
        };
        if in_rooms {
            self.seen.rooms.select(match &next.mode {
                Mode::Rooms(view) => view.open_room(),
                _ => None,
            });
        }
        self.apply(next)
    }

    fn apply(&mut self, next: Next) -> Option<Action> {
        self.mode = next.mode;
        match next.said {
            Said::Kept => {}
            Said::Cleared => self.message = None,
            Said::Shown(said) => self.message = Some(said),
        }
        next.action
    }

    fn browse(&mut self, key: KeyCode) -> Option<Action> {
        self.message = None;
        let rows = &mut self.rows;
        match key {
            KeyCode::Char('q') => return Some(Action::Quit),
            KeyCode::Char('R') => self.mode = Mode::Rooms(super::RoomsView::new(&self.seen)),
            KeyCode::Char('L') => self.mode = Mode::Usage(0),
            KeyCode::Char(quarantine::KEY) => self.mode = Mode::Quarantine(Quarantine::default()),
            KeyCode::Char(skin_picker::KEY) => {
                self.mode = Mode::Skins(SkinPicker::of(self.look, rows.scroll.get()));
            }
            KeyCode::Char('n') => self.mode = Mode::Type(Field::NewProfile, String::new()),
            KeyCode::Char('o') => return Some(Action::Own),
            KeyCode::Char('e') if self.seen.installed.is_some() => return Some(Action::Restart),
            KeyCode::Char('e') if self.seen.newer.is_some() => return Some(Action::Upgrade),
            KeyCode::Char('i') if !self.seen.ides.is_empty() => return Some(Action::Ide),
            KeyCode::Char('t') if self.seen.codeglance.installed => {
                self.mode = Mode::Board(Board::of(rows.here.dir.clone()));
            }
            KeyCode::Char('t') => self.mode = Mode::Offer(Offer::Codeglance(None)),
            KeyCode::Char('p') => {
                if let Some((from, to)) = self.seen.codeglance_newer() {
                    self.mode = Mode::Offer(Offer::Upgrade { from, to });
                }
            }
            KeyCode::Up | KeyCode::Left | KeyCode::Char('k') => {
                rows.select(rows.selected.saturating_sub(1))
            }
            KeyCode::Down | KeyCode::Right | KeyCode::Char('j') => {
                rows.select((rows.selected + 1).min(rows.count().saturating_sub(1)));
            }
            KeyCode::PageDown => rows.scroll.set(rows.scroll.get().saturating_add(PAGE)),
            KeyCode::PageUp => rows.scroll.set(rows.scroll.get().saturating_sub(PAGE)),
            _ => {
                let absent = rows.absent_selected();
                let facts = Facts::of(self);
                let next = match absent {
                    Some(kind) => absent::press(&facts, kind, key),
                    None => profile_keys::press(&facts, key),
                };
                return self.apply(next);
            }
        }
        None
    }
}

/// A key in any mode but browsing the profiles.
fn step(facts: &Facts, mode: Mode, key: KeyCode) -> Next {
    match mode {
        Mode::Browse => Next::default(),
        Mode::Type(field, text) => type_in(facts, key, field, text),
        Mode::Confirm(question) => confirm(facts, question, key),
        Mode::Pick(picker) => pick(facts, picker, key),
        Mode::Talk(found) => talks::talk(facts, found, key),
        Mode::Groups(listed) => listed.press(facts, key),
        Mode::Board(board) => board.press(key),
        Mode::Usage(first) => match key {
            KeyCode::Esc => Next::default(),
            KeyCode::Up | KeyCode::Char('k') => Next::to(Mode::Usage(first.saturating_sub(1))),
            KeyCode::Down | KeyCode::Char('j') => Next::to(Mode::Usage(
                (first + 1).min(facts.rows.profiles.len().saturating_sub(1)),
            )),
            _ => Next::to(Mode::Usage(first)),
        },
        Mode::Offer(offer) => offer.press(key),
        Mode::Rooms(view) => view.press(facts.seen, key),
        Mode::Quarantine(open) => open.press(facts, key),
        Mode::Skins(open) => open.press(key),
    }
}

fn type_in(facts: &Facts, key: KeyCode, field: Field, mut text: String) -> Next {
    match key {
        KeyCode::Esc => return Next::default().or_cleared(),
        KeyCode::Enter if field.is_a_name() && text.is_empty() => {}
        KeyCode::Enter => return typed(facts, field, text),
        KeyCode::Backspace => {
            text.pop();
        }
        KeyCode::Char(c) => text.push(c),
        _ => {}
    }
    Next::to(Mode::Type(field, text))
}

fn typed(facts: &Facts, field: Field, text: String) -> Next {
    match field {
        Field::NewProfile => return Next::act(Action::Add(text)),
        Field::NewGroup => return groups::naming(facts, text),
        _ => {}
    }
    let Some(profile) = facts.rows.current() else {
        return Next::default();
    };
    let home = profile.home.clone();
    match field {
        Field::Name if text == profile.name => Next::default(),
        Field::Name => Next::act(Action::Rename(home, text)),
        Field::Servers => Next::act(Action::Servers(home, text)),
        Field::Sites => Next::act(Action::Sites(home, text)),
        Field::Base | Field::NewProfile | Field::NewGroup => Next::act(Action::Base(home, text)),
    }
}

fn pick(facts: &Facts, picker: Picker, key: KeyCode) -> Next {
    let group = picker.group.clone();
    let next = match (picker.press(key), group) {
        (Picked::Going(picker), _) => Next::to(Mode::Pick(picker)),
        (Picked::Kept(picker), Some(name)) => groups::keep(facts, picker, name),
        (Picked::Kept(picker), None) => match facts.rows.current() {
            Some(profile) => Next::act(Action::Give(profile.home.clone(), picker.folders)),
            None => Next::default(),
        },
        (Picked::Dropped, Some(name)) => groups::back_to(facts, &name),
        (Picked::Dropped, None) => Next::default(),
    };
    next.or_cleared()
}

fn confirm(facts: &Facts, question: Question, key: KeyCode) -> Next {
    if key != KeyCode::Char('y') {
        return match question {
            Question::Ungroup(name) => groups::back_to(facts, &name),
            _ => Next::default(),
        };
    }
    let Some(profile) = facts.rows.current() else {
        return Next::default();
    };
    let home = profile.home.clone();
    Next::act(match question {
        Question::SignOut => Action::SignOut(home),
        Question::Remove => Action::Remove(home),
        Question::Ungroup(name) => Action::Ungroup(home, name),
    })
}
