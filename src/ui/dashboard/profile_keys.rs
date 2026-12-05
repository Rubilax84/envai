//! What a key does to the selected profile while browsing: what every
//! profile can do, what envai does to a profile it keeps, and what it does
//! only to a Claude it installs and starts itself.

use ratatui::crossterm::event::KeyCode;

use super::next::{Facts, Next};
use super::offer::Offer;
use super::picker::Picker;
use super::{Action, Field, Mode, Question, groups, talks};
use crate::core::folders::Folders;
use crate::core::fsutil::tilde;
use crate::core::named;
use crate::core::profile::Kind;

/// What every profile can do, the usual one included.
pub(super) fn press(facts: &Facts, key: KeyCode) -> Next {
    let Some(profile) = facts.rows.current() else {
        return Next::default();
    };
    let home = profile.home.clone();
    let starts_it = matches!(key, KeyCode::Enter | KeyCode::Char('l' | 'a'));
    if starts_it && profile.starts_own_command() && facts.seen.missing.contains(&profile.agent) {
        return Next::to(Mode::Offer(Offer::Agent(profile.agent)));
    }
    let glance = &facts.seen.codeglance;
    match key {
        KeyCode::Enter => Next::act(Action::Open(home)),
        KeyCode::Char('h') if profile.agent.is_claude() => talks::looking_back(facts, &home),
        KeyCode::Char('u') if facts.rows.is_told_here() => Next::act(Action::Unuse),
        KeyCode::Char('u') if facts.rows.can_be_used_here() => Next::act(Action::Use(home)),
        KeyCode::Char('r') => Next::to(Mode::Type(Field::Name, profile.name.clone())),
        KeyCode::Char('s') if facts.rows.can_be_default() => Next::act(Action::Default(home)),
        KeyCode::Char('a') if !glance.installed => {
            Next::to(Mode::Offer(Offer::Codeglance(Some(home))))
        }
        KeyCode::Char('a') => {
            let on = glance.on.contains(&home);
            Next::act(Action::Codeglance(home, !on))
        }
        _ if profile.kind == Kind::Usual => Next::default(),
        _ if profile.agent.agent().is_managed() => ours(facts, key),
        _ => kept(facts, key),
    }
}

/// What envai does to any profile but the usual one: its login, and the
/// profile itself where envai made it.
fn kept(facts: &Facts, key: KeyCode) -> Next {
    let Some(profile) = facts.rows.current() else {
        return Next::default();
    };
    match key {
        KeyCode::Char('l') if profile.identity.signed_in() => {
            Next::to(Mode::Confirm(Question::SignOut))
        }
        KeyCode::Char('l') => Next::act(Action::SignIn(profile.home.clone())),
        KeyCode::Char('x') if matches!(profile.kind, Kind::Made | Kind::Own) => {
            Next::to(Mode::Confirm(Question::Remove))
        }
        _ => Next::default(),
    }
}

/// What envai does only to a Claude it installs and starts itself.
fn ours(facts: &Facts, key: KeyCode) -> Next {
    let Some(profile) = facts.rows.current() else {
        return Next::default();
    };
    let home = profile.home.clone();
    let config = profile.record.as_ref().map(|record| &record.config);
    let typing =
        |field, text: Option<String>| Next::to(Mode::Type(field, text.unwrap_or_default()));
    match key {
        KeyCode::Char('v') => Next::act(Action::Update(home)),
        KeyCode::Char('d') => Next::act(Action::Doctor(home)),
        KeyCode::Char('c') => {
            let on = config.is_some_and(|config| config.confine);
            Next::act(Action::Confine(home, !on))
        }
        KeyCode::Char('f') => {
            let folders = config.map(Folders::of).unwrap_or_default();
            Next::to(Mode::Pick(Picker::new(
                folders,
                &facts.rows.here.dir,
                facts.home,
            )))
        }
        KeyCode::Char('g') => groups::listing(facts),
        KeyCode::Char('b') => {
            let base = config.and_then(|config| config.base.as_ref());
            typing(Field::Base, base.map(|path| tilde(path, facts.home)))
        }
        KeyCode::Char('w') => typing(
            Field::Sites,
            config.map(|config| named::show(&config.allow_net)),
        ),
        KeyCode::Char('m') => typing(
            Field::Servers,
            config.map(|config| named::show(&config.allow_mcp)),
        ),
        _ => kept(facts, key),
    }
}
