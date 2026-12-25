//! What Tab offers for a command line that is not finished. The shells ask,
//! so it says nothing but that and never fails.

use crate::core::agent::AgentKind;
use clap::{Arg, Command, CommandFactory};

use super::Cli;
use super::app::App;
use super::show;
use crate::core::asking;
use crate::core::config::Key;
use crate::core::fsutil::tilde;
use crate::core::program::{CLAUDE, NAMES as PROGRAM_NAMES};
use crate::core::scan::only::Only;
use crate::core::strictness::Strictness;
use crate::core::text::printable;
use crate::ui::dashboard::SKINS;
use crate::ui::report;

/// Told to a shell instead of names: these it knows better.
const DIRS: &str = ":dirs";
const FILES: &str = ":files";

pub fn run(app: &App, words: &[String]) {
    for (name, about) in offered(app, words).unwrap_or_default() {
        if printable(&name) == name {
            println!("{name}\t{about}");
        }
    }
}

/// A name and what it is.
type Offer = Vec<(String, String)>;

/// The last word is the one being typed, and may be empty.
fn offered(app: &App, words: &[String]) -> Option<Offer> {
    let (typed, before) = words.split_last()?;
    let envai = Cli::command();
    let Some((verb, before)) = before.split_first() else {
        return Some(starting(verbs(&envai), typed));
    };
    let verb = envai.find_subcommand(verb)?;
    let line = Line::read(verb, before);
    if line.is_over {
        return None;
    }
    let offer = match line.wanted {
        Wanted::Value(arg) => values(app, &line, arg),
        Wanted::Any(_) if typed.starts_with('-') => flags(verb),
        Wanted::Any(arg) => values(app, &line, arg?),
    };
    Some(match &offer[..] {
        [(only, _)] if [DIRS, FILES].contains(&only.as_str()) => offer,
        _ => starting(offer, typed),
    })
}

fn starting(mut offer: Offer, typed: &str) -> Offer {
    offer.retain(|(name, _)| name.starts_with(typed));
    offer
}

fn verbs(envai: &Command) -> Offer {
    let shown = envai.get_subcommands().filter(|verb| !verb.is_hide_set());
    shown
        .flat_map(|verb| {
            let names = [verb.get_name()].into_iter();
            let names = names.chain(verb.get_visible_aliases());
            names.map(|name| (name.to_owned(), about(verb.get_about())))
        })
        .collect()
}

fn flags(verb: &Command) -> Offer {
    let shown = verb.get_arguments().filter(|arg| !arg.is_hide_set());
    let named = shown.filter_map(|arg| Some((arg.get_long()?, about(arg.get_help()))));
    named
        .map(|(long, about)| (format!("--{long}"), about))
        .collect()
}

fn about(said: Option<&clap::builder::StyledStr>) -> String {
    said.map(ToString::to_string).unwrap_or_default()
}

enum Wanted<'a> {
    /// The value of the flag just before.
    Value(&'a Arg),
    /// A flag, or the value that is next in line, if there is one.
    Any(Option<&'a Arg>),
}

/// What was typed so far. Only a long flag takes a value.
struct Line<'a> {
    wanted: Wanted<'a>,
    /// Behind `--`, where everything is Claude's.
    is_over: bool,
    profile: Option<&'a str>,
    given: Vec<&'a str>,
}

impl<'a> Line<'a> {
    fn read(verb: &'a Command, words: &'a [String]) -> Self {
        let mut line = Self {
            wanted: Wanted::Any(None),
            is_over: false,
            profile: None,
            given: Vec::new(),
        };
        let mut waiting: Option<&Arg> = None;
        for word in words {
            if let Some(flag) = waiting.take() {
                if flag.get_id() == "profile" {
                    line.profile = Some(word);
                }
            } else if word == "--" {
                line.is_over = true;
            } else if word.starts_with('-') {
                let flag = verb.get_arguments().find(|arg| is_called(arg, word));
                waiting = flag.filter(|flag| flag.get_action().takes_values());
            } else {
                line.given.push(word);
            }
        }
        line.wanted = match waiting {
            Some(flag) => Wanted::Value(flag),
            None => Wanted::Any(next(verb, line.given.len())),
        };
        line
    }
}

fn is_called(arg: &Arg, word: &str) -> bool {
    arg.get_long()
        .is_some_and(|long| word.strip_prefix("--") == Some(long))
}

/// The last one takes the rest of them, if it takes more than one.
fn next(verb: &Command, given: usize) -> Option<&Arg> {
    let places: Vec<_> = verb.get_positionals().collect();
    let many = |arg: &&Arg| matches!(arg.get_action(), clap::ArgAction::Append);
    places
        .get(given)
        .copied()
        .or_else(|| places.last().copied().filter(many))
}

fn values(app: &App, line: &Line, arg: &Arg) -> Offer {
    match arg.get_id().as_str() {
        "profile" | "old" => profiles(app),
        "folder" | "folders" | "base" | "read" => one(DIRS),
        "path" | "trust" => one(FILES),
        "key" => Key::ALL
            .map(|key| (key.name().to_owned(), key.help().to_owned()))
            .into(),
        "value" => line.given.first().map_or(Vec::new(), |key| settings(key)),
        "channel" | "to" => several(&CHANNELS),
        "state" => several(&STATES),
        "setting" => several(&asking::WORDS),
        "skin" => SKINS
            .iter()
            .map(|skin| (skin.name.to_owned(), skin.about.to_owned()))
            .collect(),
        "group" => groups(app, line.profile),
        "program" => {
            let lines = ["stable", "latest"].map(|line| format!("{CLAUDE}@{line}"));
            let names = PROGRAM_NAMES.iter().map(ToString::to_string);
            names
                .chain(lines)
                .map(|name| (name, String::new()))
                .collect()
        }
        "installed" => installed(app),
        "names" => several(&PROGRAM_NAMES),
        "agent" => AgentKind::ALL
            .map(|kind| (kind.agent().command().to_owned(), String::new()))
            .into(),
        _ => Vec::new(),
    }
}

const CHANNELS: [&str; 3] = ["usual", "stable", "latest"];
const STATES: [&str; 2] = ["on", "off"];

fn settings(key: &str) -> Offer {
    match Key::parse(key) {
        Ok(Key::Base | Key::AllowRead | Key::AllowEdit) => one(DIRS),
        Ok(Key::Channel) => several(&CHANNELS),
        Ok(Key::Confine | Key::SandboxCommands | Key::AllowRecall | Key::Inherit) => {
            several(&STATES)
        }
        Ok(Key::Strict) => several(&Strictness::NAMES),
        Ok(Key::Judge) => several(&Only::NAMES),
        Ok(Key::AllowNet | Key::AllowMcp) => several(&["any", "none"]),
        _ => Vec::new(),
    }
}

fn one(name: &str) -> Offer {
    several(&[name])
}

fn several(names: &[&str]) -> Offer {
    let names = names.iter();
    names
        .map(|name| (name.to_string(), String::new()))
        .collect()
}

/// The programs there are to take away, Claude by each version envai keeps.
fn installed(app: &App) -> Offer {
    let kept = show::names_in(&app.paths.cache_dir).into_iter();
    let claudes = kept.map(|version| (format!("{CLAUDE}@{version}"), String::new()));
    let tools = PROGRAM_NAMES.iter().filter(|name| **name != CLAUDE);
    claudes
        .chain(tools.map(|name| (name.to_string(), String::new())))
        .collect()
}

fn profiles(app: &App) -> Offer {
    let found = app.profiles().map(|found| found.list).unwrap_or_default();
    let home = app.home();
    found
        .into_iter()
        .map(|profile| (profile.name, tilde(&profile.home, home)))
        .collect()
}

fn groups(app: &App, profile: Option<&str>) -> Offer {
    let nest = app.target(profile);
    let record = nest.and_then(|nest| app.record(&nest));
    let groups = record.map(|record| record.config.groups);
    let groups = groups.unwrap_or_default();
    let about = |folders| report::group_folders(folders, app.home());
    groups
        .iter()
        .map(|(name, folders)| (name.clone(), about(folders)))
        .collect()
}
