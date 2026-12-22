//! What a key does, in each mode, and what the answer to an action leaves
//! on the screen. `key_table` says the same in words.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::board::Board;
use super::next::{Facts, Next, Said};
use super::offer::Offer;
use super::picker::{Picked, Picker};
use super::rooms_asked::answered;
use super::settings::{self, Settings};
use super::{
    Action, AllKeys, Dashboard, Field, Mode, Quarantine, Question, RoomsView, absent, all_keys,
    groups, options, profile_keys, quarantine, talks,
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
        if let Action::Room(asked) = action {
            let next = answered(std::mem::take(&mut self.mode), asked, outcome);
            self.apply(next);
            return;
        }
        if outcome.is_err()
            && let Some(dialog) = self.reopened(action)
        {
            self.mode = std::mem::take(&mut self.mode).under(dialog);
        }
        self.message = Some(outcome);
    }

    /// What an action was typed or chosen in, with that still in it.
    fn reopened(&self, action: &Action) -> Option<Mode> {
        match action {
            Action::Rename(_, text) => Some(Mode::Type(Field::Name, text.clone())),
            Action::Set(_, key, text) => options::retyped(*key, text),
            Action::Group(_, name, folders) => {
                let picker = Picker::new(folders.clone(), &self.rows.here.dir, &self.home);
                Some(Mode::Pick(picker.of_group(name)))
            }
            _ => None,
        }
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
        let next = match std::mem::take(&mut self.mode) {
            Mode::Browse => return self.browse(key),
            mode => step(&Facts::of(self), mode, key),
        };
        self.apply(next)
    }

    fn apply(&mut self, next: Next) -> Option<Action> {
        self.mode = next.mode;
        // The room that is read is followed, also behind what stands over it.
        let read = self.mode.rooms().and_then(RoomsView::open_room);
        self.seen.rooms.select(read);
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
            KeyCode::Char('R') => self.mode = Mode::Rooms(RoomsView::new(&self.seen)),
            KeyCode::Char('L') => self.mode = Mode::Usage(0),
            KeyCode::Char(quarantine::KEY) => self.mode = Mode::Quarantine(Quarantine::default()),
            KeyCode::Char(settings::KEY) => self.mode = Mode::Settings(Settings::default()),
            KeyCode::Char(all_keys::KEY) => self.mode = Mode::Keys(AllKeys::default()),
            KeyCode::Char('n') => self.mode = Mode::Type(Field::NewProfile, String::new()),
            KeyCode::Char('o') => return Some(Action::Own),
            KeyCode::Char('e') if self.seen.installed.is_some() => return Some(Action::Restart),
            KeyCode::Char('e') if self.seen.newer.is_some() => return Some(Action::Upgrade),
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
pub(super) fn step(facts: &Facts, mode: Mode, key: KeyCode) -> Next {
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
        Mode::Details(page) => page.press(key),
        Mode::Keys(open) => open.press(key),
        Mode::Offer(offer) => offer.press(key),
        Mode::Rooms(view) => view.press(facts.seen, key),
        Mode::Decision(page) => page.press(key),
        Mode::Reopen(open) => open.press(key),
        Mode::Quarantine(open) => open.press(facts, key),
        Mode::Watch(open) => open.press_alone(key),
        Mode::Skins(open) => open.press(key),
        Mode::Settings(open) => open.press(facts, key),
    }
}

fn type_in(facts: &Facts, key: KeyCode, field: Field, mut text: String) -> Next {
    match key {
        KeyCode::Esc => return Next::default().or_cleared(),
        KeyCode::Enter if field.is_a_name() && text.is_empty() => {}
        KeyCode::Enter => return typed(facts, field, text),
        key => edit(&mut text, key),
    }
    Next::to(Mode::Type(field, text))
}

/// What a key does to a line being typed.
pub(super) fn edit(text: &mut String, key: KeyCode) {
    match key {
        KeyCode::Backspace => {
            text.pop();
        }
        KeyCode::Char(c) => text.push(c),
        _ => {}
    }
}

fn typed(facts: &Facts, field: Field, text: String) -> Next {
    match field {
        Field::NewProfile => Next::act(Action::Add(text)),
        Field::NewGroup => groups::naming(facts, text),
        Field::Option(key) => options::set(facts, key, text),
        Field::Name => match facts.rows.current() {
            Some(profile) if profile.name != text => {
                Next::act(Action::Rename(profile.home.clone(), text))
            }
            _ => Next::default(),
        },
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
        Question::Set(key, value, _) => Action::Set(home, key, value),
    })
}
