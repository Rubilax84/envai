//! What a key does, in each mode, and what the answer to an action leaves
//! on the screen. The keys along the bottom say the same in `keys`.

use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::board::Board;
use super::offer::Offer;
use super::picker::{Picked, Picker};
use super::{Action, Dashboard, Field, Mode, Question};
use crate::core::folders::Folders;
use crate::core::fsutil::tilde;
use crate::core::named;
use crate::core::profile::Kind;

/// Lines a page key moves the details by.
const PAGE: u16 = 5;

impl Dashboard {
    /// What was typed is not lost with the action: it is there to be put right.
    pub fn answer(&mut self, action: &Action, outcome: Result<String, String>) {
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
        match std::mem::replace(&mut self.mode, Mode::Browse) {
            Mode::Browse => self.browse(key),
            Mode::Type(field, text) => self.type_in(key, field, text),
            Mode::Confirm(question) => self.confirm(question, key),
            Mode::Pick(picker) => self.pick(picker, key),
            Mode::Talk(talks) => self.talk(talks, key),
            Mode::Groups(listed) => {
                self.in_groups(listed, key);
                None
            }
            Mode::Board(board) => {
                self.on_board(board, key);
                None
            }
            Mode::Offer(offer) => self.on_offer(offer, key),
        }
    }

    fn browse(&mut self, key: KeyCode) -> Option<Action> {
        self.message = None;
        let rows = &mut self.rows;
        match key {
            KeyCode::Char('q') => return Some(Action::Quit),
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
            KeyCode::Up | KeyCode::Char('k') => rows.select(rows.selected.saturating_sub(1)),
            KeyCode::Down | KeyCode::Char('j') => {
                rows.select((rows.selected + 1).min(rows.count().saturating_sub(1)));
            }
            KeyCode::PageDown => rows.scroll.set(rows.scroll.get().saturating_add(PAGE)),
            KeyCode::PageUp => rows.scroll.set(rows.scroll.get().saturating_sub(PAGE)),
            _ => match rows.absent_selected() {
                Some(kind) => return self.on_absent(kind, key),
                None => return self.on_any(key),
            },
        }
        None
    }

    /// What every profile can do, the usual one included.
    fn on_any(&mut self, key: KeyCode) -> Option<Action> {
        let profile = self.rows.current()?;
        let home = profile.home.clone();
        let starts_it = matches!(key, KeyCode::Enter | KeyCode::Char('l' | 'a'));
        if starts_it && profile.starts_own_command() && self.seen.missing.contains(&profile.agent) {
            self.mode = Mode::Offer(Offer::Agent(profile.agent));
            return None;
        }
        match key {
            KeyCode::Enter => Some(Action::Open(home)),
            KeyCode::Char('h') if profile.agent.is_claude() => {
                self.look_back(&home);
                None
            }
            KeyCode::Char('u') if self.rows.is_told_here() => Some(Action::Unuse),
            KeyCode::Char('u') if self.rows.can_be_used_here() => Some(Action::Use(home)),
            KeyCode::Char('r') => {
                self.mode = Mode::Type(Field::Name, profile.name.clone());
                None
            }
            KeyCode::Char('s') if self.rows.can_be_default() => Some(Action::Default(home)),
            KeyCode::Char('a') if !self.seen.codeglance.installed => {
                self.mode = Mode::Offer(Offer::Codeglance(Some(home)));
                None
            }
            KeyCode::Char('a') => {
                let on = self.seen.codeglance.on.contains(&home);
                Some(Action::Codeglance(home, !on))
            }
            _ if profile.kind == Kind::Usual => None,
            _ if profile.agent.agent().is_managed() => self.on_ours(key),
            _ => self.on_kept(key),
        }
    }

    /// What envai does to any profile but the usual one: its login, and the
    /// profile itself where envai made it.
    fn on_kept(&mut self, key: KeyCode) -> Option<Action> {
        let profile = self.rows.current()?;
        let home = profile.home.clone();
        match key {
            KeyCode::Char('l') if profile.identity.signed_in() => {
                self.mode = Mode::Confirm(Question::SignOut);
                None
            }
            KeyCode::Char('l') => Some(Action::SignIn(home)),
            KeyCode::Char('x') if matches!(profile.kind, Kind::Made | Kind::Own) => {
                self.mode = Mode::Confirm(Question::Remove);
                None
            }
            _ => None,
        }
    }

    /// What envai does only to a Claude it installs and starts itself.
    fn on_ours(&mut self, key: KeyCode) -> Option<Action> {
        let profile = self.rows.current()?;
        let home = profile.home.clone();
        let config = profile.record.as_ref().map(|record| &record.config);
        match key {
            KeyCode::Char('v') => Some(Action::Update(home)),
            KeyCode::Char('d') => Some(Action::Doctor(home)),
            KeyCode::Char('c') => {
                let on = config.is_some_and(|config| config.confine);
                Some(Action::Confine(home, !on))
            }
            KeyCode::Char('f') => {
                let folders = config.map(Folders::of).unwrap_or_default();
                self.mode = Mode::Pick(Picker::new(folders, &self.rows.here.dir, &self.home));
                None
            }
            KeyCode::Char('g') => {
                self.list_groups();
                None
            }
            KeyCode::Char('b') => {
                let base = config.and_then(|config| config.base.as_ref());
                let base = base.map(|path| tilde(path, &self.home));
                self.mode = Mode::Type(Field::Base, base.unwrap_or_default());
                None
            }
            KeyCode::Char('w') => {
                let sites = config.map(|config| named::show(&config.allow_net));
                self.mode = Mode::Type(Field::Sites, sites.unwrap_or_default());
                None
            }
            KeyCode::Char('m') => {
                let servers = config.map(|config| named::show(&config.allow_mcp));
                self.mode = Mode::Type(Field::Servers, servers.unwrap_or_default());
                None
            }
            _ => self.on_kept(key),
        }
    }

    fn type_in(&mut self, key: KeyCode, field: Field, mut text: String) -> Option<Action> {
        match key {
            KeyCode::Esc => {
                self.message = None;
                return None;
            }
            KeyCode::Enter if field.is_a_name() && text.is_empty() => {}
            KeyCode::Enter => return self.typed(field, text),
            KeyCode::Backspace => {
                text.pop();
            }
            KeyCode::Char(c) => text.push(c),
            _ => {}
        }
        self.mode = Mode::Type(field, text);
        None
    }

    fn typed(&mut self, field: Field, text: String) -> Option<Action> {
        match field {
            Field::NewProfile => return Some(Action::Add(text)),
            Field::NewGroup => {
                self.name_group(text);
                return None;
            }
            _ => {}
        }
        let profile = self.rows.current()?;
        let home = profile.home.clone();
        match field {
            Field::Name if text == profile.name => None,
            Field::Name => Some(Action::Rename(home, text)),
            Field::Servers => Some(Action::Servers(home, text)),
            Field::Sites => Some(Action::Sites(home, text)),
            Field::Base | Field::NewProfile | Field::NewGroup => Some(Action::Base(home, text)),
        }
    }

    fn pick(&mut self, picker: Picker, key: KeyCode) -> Option<Action> {
        self.message = None;
        let group = picker.group.clone();
        match picker.press(key) {
            Picked::Going(picker) => self.mode = Mode::Pick(picker),
            Picked::Kept(picker) => {
                if let Some(name) = group {
                    return self.keep_group(picker, name);
                }
                let home = self.rows.current()?.home.clone();
                return Some(Action::Give(home, picker.folders));
            }
            Picked::Dropped => {
                if let Some(name) = group {
                    self.back_to_groups(&name);
                }
            }
        }
        None
    }

    fn confirm(&mut self, question: Question, key: KeyCode) -> Option<Action> {
        if key != KeyCode::Char('y') {
            if let Question::Ungroup(name) = question {
                self.back_to_groups(&name);
            }
            return None;
        }
        let home = self.rows.current()?.home.clone();
        Some(match question {
            Question::SignOut => Action::SignOut(home),
            Question::Remove => Action::Remove(home),
            Question::Ungroup(name) => Action::Ungroup(home, name),
        })
    }
}
