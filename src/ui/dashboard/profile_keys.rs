//! What a key does to the selected profile while browsing: what every
//! profile can do, what envai does to a profile it keeps, and what it does
//! only to a Claude it installs and starts itself.

use ratatui::crossterm::event::KeyCode;

use super::next::{Facts, Next};
use super::offer::Offer;
use super::{Action, DetailsPage, Field, Mode, Question, details_page, talks};
use crate::core::profile::Kind;
use crate::core::talks::has_history;

/// What every profile can do, the usual one included.
pub(super) fn press(facts: &Facts, key: KeyCode) -> Next {
    let Some(profile) = facts.rows.current() else {
        return Next::default();
    };
    let home = profile.home.clone();
    let starts_it = matches!(key, KeyCode::Enter | KeyCode::Char('l'));
    if starts_it && facts.lacks_agent_of(profile) {
        return Next::to(Mode::Offer(Offer::Agent(profile.agent)));
    }
    match key {
        KeyCode::Enter => Next::act(Action::Open(home)),
        KeyCode::Char('h') if has_history(profile.agent) => talks::looking_back(facts, &home),
        KeyCode::Char('u') if facts.rows.is_told_here() => Next::act(Action::Unuse),
        KeyCode::Char('u') if facts.rows.can_be_used_here() => Next::act(Action::Use(home)),
        KeyCode::Char(details_page::KEY) => Next::to(Mode::Details(DetailsPage::default())),
        KeyCode::Char('r') => Next::to(Mode::Type(Field::Name, profile.name.clone())),
        _ if profile.kind == Kind::Usual => Next::default(),
        _ if profile.agent.agent().is_managed() => ours(facts, key),
        _ => kept(facts, key),
    }
}

/// What envai does to any profile but the usual one: its login, and removing it.
fn kept(facts: &Facts, key: KeyCode) -> Next {
    let Some(profile) = facts.rows.current() else {
        return Next::default();
    };
    match key {
        KeyCode::Char('l') if profile.identity.signed_in() => {
            Next::to(Mode::Confirm(Question::SignOut))
        }
        KeyCode::Char('l') => Next::act(Action::SignIn(profile.home.clone())),
        KeyCode::Char('x') if profile.kind.can_be_removed() => {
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
    match key {
        KeyCode::Char('v') => Next::act(Action::Update(home)),
        KeyCode::Char('d') => Next::act(Action::Doctor(home)),
        _ => kept(facts, key),
    }
}
