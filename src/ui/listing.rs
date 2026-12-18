//! The lists a person reads: profiles, what starts here, versions.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use console::measure_text_width;
use serde_json::{Value, json};

use super::ago::since_millis;
use super::limits::said;
use super::theme::{accent, bad, badge, banner, dim, good, tinted};
use crate::core::fsutil::tilde;
use crate::core::identity::{Login, UNSEEN};
use crate::core::limits::Limits;
use crate::core::os::THIS_COMPUTER;
use crate::core::profile::{Kind, Link, Profile};
use crate::core::registry::Record;
use crate::core::release::Version;
use crate::core::sessions::{Live, Session};

/// Why this profile starts in this folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    Told(PathBuf),
    Own(PathBuf),
    Default,
    /// The terminal names it: the folder's `.envrc`, or nobody knows who.
    Terminal(Option<PathBuf>),
}

impl Reason {
    /// The folder that decided it.
    pub fn folder(&self) -> Option<&Path> {
        match self {
            Self::Told(root) | Self::Own(root) | Self::Terminal(Some(root)) => Some(root),
            Self::Default | Self::Terminal(None) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Starts {
    pub profile: PathBuf,
    pub reason: Reason,
}

/// Where a profile is used, as a person would say it.
pub struct Row {
    pub place: String,
    pub note: &'static str,
    pub here: bool,
}

/// `starts` is what each agent starts where the person is.
pub fn rows(profile: &Profile, starts: &[Starts], home: &Path) -> Vec<Row> {
    let starts = starts.iter().find(|starts| starts.profile == profile.home);
    let here = |reason: &dyn Fn(&Reason) -> bool| starts.is_some_and(|s| reason(&s.reason));
    let mut rows: Vec<Row> = profile
        .folders
        .iter()
        .map(|(folder, link)| Row {
            place: tilde(folder, home),
            note: match link {
                Link::Told => "",
                Link::Own => "its own login",
                Link::Envrc => "by .envrc",
            },
            here: here(&|reason| reason.folder() == Some(folder.as_path())),
        })
        .collect();
    // The terminal names it where no folder does: that is where it is used.
    // Only an agent with a home variable can be named so.
    let named = here(&|reason| *reason == Reason::Terminal(None));
    if let Some(var) = profile.agent.agent().home_var().filter(|_| named) {
        rows.push(Row {
            place: format!("this terminal ({var})"),
            note: "",
            here: true,
        });
    }
    if profile.is_default {
        rows.push(Row {
            place: "everywhere else".into(),
            note: "",
            here: here(&|reason| *reason == Reason::Default),
        });
    }
    rows
}

/// One session at work: where, how long, and what it is at.
pub fn running(session: &Session, now: SystemTime, home: &Path) -> String {
    let place = tilde(&session.folder, home);
    let lasts = since_millis(session.since, now);
    let more = session.status.as_deref().into_iter().chain(session.from);
    let parts = [place.as_str(), lasts.as_str()].into_iter().chain(more);
    parts.collect::<Vec<_>>().join(", ")
}

/// A Claude goes on as it started however the one on disk changes.
pub fn restart(session: &Session) -> Option<String> {
    let next = session.restarts_into.as_ref()?;
    let runs = session.version.as_ref()?;
    Some(format!("runs {runs}, restart for {next}"))
}

pub fn account(profile: &Profile) -> String {
    match (&profile.identity.email, profile.identity.login) {
        (Some(email), Login::Held) => email.clone(),
        (None, Login::Held) => "signed in".into(),
        (_, Login::Unseen) => UNSEEN.into(),
        _ => "not signed in".into(),
    }
}

fn account_line(profile: &Profile) -> String {
    let account = account(profile);
    match profile.identity.login {
        Login::Held => account,
        Login::Absent => bad(account),
        Login::Unseen => dim(account),
    }
}

/// The plan goes with a login: an old one says nothing about now.
pub fn plan(profile: &Profile) -> Option<&str> {
    let plan = profile.identity.plan.as_deref();
    plan.filter(|_| profile.identity.signed_in())
}

/// The words on a profile's badge: the agent it is of, then its plan when it
/// has one ("Claude Max 5x", "Codex"). A plan alone left a Claude profile
/// beside Codex and Antigravity without saying it was Claude.
pub fn tag(profile: &Profile) -> String {
    let agent = profile.agent.agent().title();
    match plan(profile) {
        Some(plan) => format!("{agent} {plan}"),
        None => agent.into(),
    }
}

/// What else tells one profile from another, in a few words.
pub fn details(profile: &Profile, home: &Path) -> Vec<String> {
    let mut details = Vec::new();
    if let Some(company) = profile
        .identity
        .company
        .as_ref()
        .filter(|_| profile.identity.signed_in())
    {
        details.push(company.clone());
    }
    if let Some(record) = &profile.record {
        if let Some(installed) = &record.installed {
            details.push(format!("Claude {}", installed.version));
        }
        if let Some(base) = &record.config.base {
            details.push(format!("base {}", tilde(base, home)));
        }
        if record.config.confine {
            details.push("confined".into());
        }
    }
    details
}

/// How wide the columns are, and the terminal.
struct Room {
    names: usize,
    plans: usize,
    line: usize,
}

/// `line` is how wide the terminal is: what does not fit goes under.
/// `limits` are the Claude profiles' windows, where they were worked out.
pub fn list(
    profiles: &[Profile],
    starts: &[Starts],
    live: &Live,
    limits: &BTreeMap<PathBuf, Limits>,
    home: &Path,
    line: usize,
) -> String {
    let names = name_width(profiles);
    let room = Room {
        names,
        plans: width(profiles.iter().map(tag)) + 2,
        line,
    };
    let count = match profiles.len() {
        1 => "1 profile".into(),
        n => format!("{n} profiles"),
    };
    let mut lines = vec![format!("{}  {}", banner(profiles.len()), dim(count))];
    for (index, profile) in profiles.iter().enumerate() {
        lines.push(String::new());
        lines.extend(entry(index, profile, starts, home, &room));
        if let Some(limits) = limits.get(&profile.home) {
            lines.push(format!("  {}", dim(said(limits, SystemTime::now()))));
        }
        for session in live.get(&profile.home).into_iter().flatten() {
            let value = running(session, SystemTime::now(), home);
            lines.push(format!("  {} {}", good("▶"), dim(value)));
            if let Some(restart) = restart(session) {
                lines.push(format!("    {}", accent(restart)));
            }
        }
    }
    lines.join("\n")
}

pub fn name_width(profiles: &[Profile]) -> usize {
    width(profiles.iter().map(|profile| profile.name.as_str()))
}

/// One line to choose a profile by.
pub fn choice(index: usize, profile: &Profile, names: usize) -> String {
    let name = pad(tinted(index, &profile.name), names);
    format!("{name}  {}  {}", account(profile), tag(profile))
}

fn entry(
    index: usize,
    profile: &Profile,
    starts: &[Starts],
    home: &Path,
    room: &Room,
) -> Vec<String> {
    let dot = if profile.identity.signed_in() {
        tinted(index, "●")
    } else {
        dim("○")
    };
    let name = pad(tinted(index, &profile.name), room.names);
    let badge = badge(index, &tag(profile));
    let account = account_line(profile);
    let mut head = format!("{dot} {name}  {}  {account}", pad(badge, room.plans));
    let details = details(profile, home);
    let details = details.join("  ");
    let one_line = measure_text_width(&head) + 2 + measure_text_width(&details) <= room.line;
    let mut lines = Vec::new();
    match (details.is_empty(), one_line) {
        (true, _) => lines.push(head),
        (false, true) => {
            head.push_str(&format!("  {}", dim(details)));
            lines.push(head);
        }
        (false, false) => lines.extend([head, format!("  {}", dim(details))]),
    }
    let rows = rows(profile, starts, home);
    if rows.is_empty() {
        lines.push(format!("  {}", dim("not used in any folder")));
    }
    let last = rows.len().saturating_sub(1);
    for (n, row) in rows.iter().enumerate() {
        let branch = tinted(index, if n == last { "╰" } else { "├" });
        let mut line = format!("  {branch} {}", row.place);
        if !row.note.is_empty() {
            line.push_str(&format!("  {}", dim(row.note)));
        }
        if row.here {
            line.push_str(&format!("  {}", accent("◀ you are here")));
        }
        lines.push(line);
    }
    lines
}

pub fn current(profiles: &[Profile], starts: &Starts, cwd: &Path, home: &Path) -> String {
    let found = profiles
        .iter()
        .enumerate()
        .find(|(_, p)| p.home == starts.profile);
    let why = match &starts.reason {
        Reason::Told(root) if root == cwd => "this folder uses it".into(),
        Reason::Told(root) => format!("{} uses it, with all in it", tilde(root, home)),
        Reason::Own(root) => format!("it lives in {}", tilde(root, home)),
        Reason::Default => "no other profile is used here".into(),
        Reason::Terminal(Some(root)) => format!("{}/.envrc says so", tilde(root, home)),
        Reason::Terminal(None) => "this terminal sets CLAUDE_CONFIG_DIR".into(),
    };
    let Some((index, profile)) = found else {
        return format!(
            "{} {}  {}",
            accent("●"),
            tilde(&starts.profile, home),
            dim(format!("in {}: {why}", tilde(cwd, home)))
        );
    };
    let badge = format!("{}  ", badge(index, &tag(profile)));
    let account = account_line(profile);
    format!(
        "{} {}  {badge}{account}\n  {}",
        tinted(index, "●"),
        tinted(index, &profile.name),
        dim(format!("in {}: {why}", tilde(cwd, home)))
    )
}

pub fn versions(versions: &BTreeMap<Version, Vec<String>>) -> String {
    if versions.is_empty() {
        return format!(
            "No Claude on {THIS_COMPUTER} yet. envai add <name> makes a profile and installs one."
        );
    }
    let width = width(versions.keys().map(Version::to_string));
    let lines = versions.iter().rev().map(|(version, users)| {
        let dot = if users.is_empty() {
            dim("○")
        } else {
            good("●")
        };
        let users = if users.is_empty() {
            dim("not used")
        } else {
            users.join(", ")
        };
        format!(
            "{dot} {version:<width$}  {users}",
            version = version.to_string()
        )
    });
    lines.collect::<Vec<_>>().join("\n")
}

pub fn json(profiles: &[Profile], live: &Live) -> Value {
    let one = |profile: &Profile| {
        let folders: BTreeMap<String, &str> = profile
            .folders
            .iter()
            .map(|(folder, link)| (folder.display().to_string(), link_name(*link)))
            .collect();
        json!({
            "name": profile.name,
            "agent": profile.agent,
            "kind": kind_name(profile.kind),
            "home": profile.home,
            "signedIn": profile.identity.login.known(),
            "email": profile.identity.email,
            "plan": profile.identity.plan,
            "company": profile.identity.company,
            "default": profile.is_default,
            "folders": folders,
            "running": live.get(&profile.home).into_iter().flatten().collect::<Vec<_>>(),
            "record": profile.record.as_ref().map(Record::without_values),
        })
    };
    Value::Array(profiles.iter().map(one).collect())
}

fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Usual => "usual",
        Kind::Found => "found",
        Kind::Made => "made",
        Kind::Own => "own",
    }
}

fn link_name(link: Link) -> &'static str {
    match link {
        Link::Told => "told",
        Link::Own => "own",
        Link::Envrc => "envrc",
    }
}

fn width(texts: impl Iterator<Item = impl AsRef<str>>) -> usize {
    texts
        .map(|text| measure_text_width(text.as_ref()))
        .max()
        .unwrap_or(0)
}

/// Pads what may already hold colours.
fn pad(text: String, to: usize) -> String {
    let missing = to.saturating_sub(measure_text_width(&text));
    text + &" ".repeat(missing)
}

/// Beside the list and not in it: a script that reads the list is not told.
pub fn newer(version: &Version) -> String {
    dim(format!("\nenvai {version} is out: envai upgrade")).to_string()
}
