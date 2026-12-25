//! The options of the selected profile, as they are changed from the
//! settings: what each is shown as, what opens to change it, and what is
//! asked first. `commands::config` is what takes or refuses a value.

use std::borrow::Cow;

use super::next::{Facts, Next};
use super::picker::Picker;
use super::{Action, Field, Mode, Question, loosening};
use crate::core::config::{Key, NestConfig};
use crate::core::folders::Folders;
use crate::core::profile::Kind;
use crate::core::scan::only::UNSET;
use crate::core::strictness::Strictness;

/// What `config` takes for an empty list.
const NOTHING: &str = "none";
const CLEARS: &str = "All of the list is forgotten. envai keeps no copy of it.";
/// One of the characters that are not to be read over a shoulder.
const VEIL: char = '•';

/// How a person changes one.
enum By {
    /// From one of these to the next, and around.
    Turning(&'static [&'static str]),
    /// In a line, which says what may be typed.
    Typing(&'static str),
    /// In a line that is never shown: it may hold a password or a token.
    Secret(&'static str),
    /// In the tree of folders, those to read and to change together.
    Folders,
}

/// A key with no place here does not compile, and so is not left out.
fn by(key: Key) -> By {
    match key {
        Key::Confine | Key::SandboxCommands | Key::AllowRecall | Key::Inherit => {
            By::Turning(&["off", "on"])
        }
        Key::Strict => By::Turning(&Strictness::NAMES),
        Key::AllowRead | Key::AllowEdit => By::Folders,
        Key::Base => By::Typing("a folder, empty for none"),
        Key::Channel => By::Typing("usual, stable, latest or 2.1.330"),
        Key::AllowNet => By::Typing("any, none or *.npmjs.org,…"),
        Key::AllowMcp => By::Typing("any, none or their names"),
        Key::Judge => By::Typing("off, local, claude, codex, antigravity or unset"),
        Key::EnvKeep => By::Typing("their names, empty for none"),
        Key::GhConfig => By::Typing("a folder, empty for none"),
        Key::Env => By::Secret("NAME=value,… in place of the whole list; none clears it"),
        Key::Args => By::Secret("--flag=value,… in place of the whole list; none clears it"),
    }
}

/// envai keeps options only for a Claude it starts, which the usual one is not.
pub(super) fn are_kept(facts: &Facts) -> bool {
    facts
        .rows
        .current()
        .is_some_and(|profile| profile.kind != Kind::Usual && profile.agent.agent().is_managed())
}

/// The options of the selected profile; the first ones of a profile envai
/// has written nothing for.
fn kept<'a>(facts: &Facts<'a>) -> Cow<'a, NestConfig> {
    let record = facts.rows.current().and_then(|p| p.record.as_ref());
    match record {
        Some(record) => Cow::Borrowed(&record.config),
        None => Cow::Owned(NestConfig::default()),
    }
}

/// The value as it may stand on a screen.
pub(super) fn shown(facts: &Facts, key: Key) -> String {
    kept(facts).shown(key, facts.home)
}

/// What Enter does on it.
pub(super) fn change(facts: &Facts, key: Key) -> Next {
    match by(key) {
        By::Turning(states) => {
            let now = shown(facts, key);
            let at = states.iter().position(|state| *state == now);
            let next = at.map_or(0, |at| (at + 1) % states.len());
            set(facts, key, states[next].into())
        }
        By::Typing(_) => typing(key, editable(key, shown(facts, key))),
        By::Secret(_) => typing(key, String::new()),
        By::Folders => {
            let folders = Folders::of(&kept(facts));
            let picker = Picker::new(folders, &facts.rows.here.dir, facts.home);
            Next::to(Mode::Pick(picker))
        }
    }
}

fn typing(key: Key, text: String) -> Next {
    Next::to(Mode::Type(Field::Option(key), text))
}

/// A list that may hold nothing at all says so in a word; the rest are typed
/// from an empty line.
fn editable(key: Key, shown: String) -> String {
    let is_a_limit = matches!(key, Key::AllowNet | Key::AllowMcp);
    let is_empty = shown == NOTHING || (key == Key::Judge && shown == UNSET);
    match is_empty && !is_a_limit {
        true => String::new(),
        false => shown,
    }
}

/// The value kept, or asked about first where it opens something or throws a
/// list away. One that will not do is for `config` to refuse.
pub(super) fn set(facts: &Facts, key: Key, text: String) -> Next {
    let Some(profile) = facts.rows.current() else {
        return Next::default();
    };
    if matches!(by(key), By::Secret(_)) && text.trim().is_empty() {
        return Next::default().or_cleared();
    }
    let before = kept(facts);
    let mut after = before.clone().into_owned();
    if after.set(key, &text, facts.home).is_ok() {
        if clears(key, &before, &after) {
            return ask(key, NOTHING.into(), CLEARS);
        }
        if let Some(means) = loosening::opens(&before, &after) {
            return ask(key, text, means);
        }
    }
    Next::act(Action::Set(profile.home.clone(), key, text))
}

fn ask(key: Key, value: String, means: &'static str) -> Next {
    Next::to(Mode::Confirm(Question::Set(key, value, means)))
}

/// What was typed once cannot be read back from the screen.
fn clears(key: Key, before: &NestConfig, after: &NestConfig) -> bool {
    match key {
        Key::Env => !before.env.is_empty() && after.env.is_empty(),
        Key::Args => !before.args.is_empty() && after.args.is_empty(),
        _ => false,
    }
}

/// The line a refused value was typed in, with it still there; nothing for
/// one that was not typed.
pub(super) fn retyped(key: Key, text: &str) -> Option<Mode> {
    match by(key) {
        By::Typing(_) | By::Secret(_) => Some(Mode::Type(Field::Option(key), text.into())),
        By::Turning(_) | By::Folders => None,
    }
}

/// What may be typed for it.
pub(super) fn hint(key: Key) -> &'static str {
    match by(key) {
        By::Typing(hint) | By::Secret(hint) => hint,
        By::Turning(_) | By::Folders => "",
    }
}

/// The question a value is asked with.
pub(super) fn asked(key: Key, value: &str, name: &str) -> String {
    let key_name = key.name();
    match by(key) {
        By::Turning(_) => format!(" Turn {key_name} {value} for {name}? "),
        By::Secret(_) => format!(" Clear {key_name} of {name}? "),
        By::Typing(_) if key == Key::Judge => match value.trim() {
            "" | NOTHING | UNSET => format!(" Take {key_name} of {name} away? "),
            value => format!(" Set {key_name} of {name} to {value}? "),
        },
        By::Typing(_) | By::Folders => format!(" Let {key_name} of {name} be any? "),
    }
}

/// The line being typed as it may stand on a screen.
pub(super) fn on_screen(key: Key, text: &str) -> String {
    match by(key) {
        By::Secret(_) => veiled(key, text),
        _ => text.into(),
    }
}

/// Of each item only its name is left, up to and with the `=`. What is not
/// plainly a name is a secret too: a token may end in `=`.
fn veiled(key: Key, text: &str) -> String {
    let is_name = |name: &str| match key {
        Key::Args => name.starts_with('-'),
        _ => !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
    };
    let item = |item: &str| {
        let named = item
            .split_once('=')
            .filter(|(name, _)| is_name(name.trim_start()));
        let clear = named.map_or(0, |(name, _)| name.len() + 1);
        let hidden = item[clear..].chars().map(|_| VEIL);
        item[..clear].chars().chain(hidden).collect::<String>()
    };
    text.split(',').map(item).collect::<Vec<_>>().join(",")
}
