use std::iter;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::core::account::Account;
use crate::core::agent::AgentKind;
use crate::core::base::BaseContents;
use crate::core::config::{Key, NestConfig};
use crate::core::doctor::{Finding, Verdict};
use crate::core::folders::Folders;
use crate::core::fsutil::{pasteable, tilde};
use crate::core::ide::{Ide, State};
use crate::core::named;
use crate::core::nest::Nest;
use crate::core::registry::Record;
use crate::core::text::printable;
use crate::core::typing::Typing;
use crate::core::why::{Answer, Reason};

use super::ending::{Ending, RENEW};
use super::theme::{accent, bad, dim, good};

const LABEL: usize = 10;

/// One fact under its label, as every page here says it.
pub fn row(label: &str, value: impl std::fmt::Display) -> String {
    format!("  {}{value}", dim(format!("{label:<LABEL$}")))
}

/// The facts of one profile, as label and value.
pub fn facts(
    record: &Record,
    account: &Account,
    now: SystemTime,
    home: &Path,
) -> Vec<(&'static str, String)> {
    let mut facts = who(account);
    facts.extend(expiry(account, now));
    facts.extend(settings_facts(record, home));
    facts
}

fn who(account: &Account) -> Vec<(&'static str, String)> {
    let plan = account.plan().map(|plan| ("Plan", plan));
    let account = ("Account", account.label());
    [account].into_iter().chain(plan).collect()
}

/// Said only when Claude said when the login ends.
fn expiry(account: &Account, now: SystemTime) -> Vec<(&'static str, String)> {
    let Some(ends) = account.login_ends() else {
        return Vec::new();
    };
    let ending = Ending::of(ends, now);
    let text = match ending {
        Ending::Later(_) => ending.text(),
        Ending::Soon(_) => accent(ending.text()),
        Ending::Over => bad(ending.text()),
    };
    let renew = ending.is_pressing().then(|| ("", dim(RENEW)));
    [("Login", text)].into_iter().chain(renew).collect()
}

/// The agent's own profile, which envai leaves as it is.
pub fn usual(title: &str) -> String {
    format!("Your usual {title}. envai leaves it as it is.")
}

/// A profile of an agent envai starts as the person has it installed.
pub fn plain(title: &str) -> String {
    format!("Your own {title}, started on this profile. Its login stays here.")
}

/// What was set for it. The status page and the dashboard show the same.
pub fn settings_facts(record: &Record, home: &Path) -> Vec<(&'static str, String)> {
    let config = &record.config;
    let mut facts = vec![
        ("Claude", version(record)),
        ("Base", config.get(Key::Base, home)),
    ];
    if let Some(base) = &config.base {
        facts.push(("", BaseContents::read(base).summary()));
    }
    facts.push(("Files", files(config)));
    if config.holds_commands() {
        facts.extend(given(config, home));
        let groups = config.groups.iter().enumerate();
        facts.extend(groups.map(|(n, (name, folders))| {
            let label = if n == 0 { "Groups" } else { "" };
            (label, group(name, folders, home))
        }));
        facts.push(("Sites", named::told(&config.allow_net)));
    }
    if config.confine || config.allow_mcp.is_some() {
        facts.push(("MCP", named::told(&config.allow_mcp)));
    }
    facts.push(("Parents", parents(config).into()));
    facts
}

/// What a setting is for, to a person who sees its name for the first time.
pub fn meaning(label: &str) -> Option<&'static str> {
    const MEANINGS: [(&str, &str); 7] = [
        (
            "Claude",
            "The version it runs. Usual is the one outside envai.",
        ),
        ("Base", "A folder of skills and rules that profiles share."),
        ("Files", "What Claude may read and change."),
        ("Groups", "A session in a folder of one may use the others."),
        ("Sites", "What its commands may reach on the network."),
        ("MCP", "The servers it takes along. No limit holds them."),
        ("Parents", "CLAUDE.md files of the folders above."),
    ];
    let found = MEANINGS.iter().find(|(of, _)| *of == label);
    found.map(|(_, means)| *means)
}

fn version(record: &Record) -> String {
    match &record.installed {
        Some(installed) => format!("{} ({})", installed.version, record.config.channel),
        None => format!("installed on the first start ({})", record.config.channel),
    }
}

pub fn files(config: &NestConfig) -> String {
    match (config.confine, config.sandbox_commands) {
        (true, _) => {}
        (false, true) => return "no limit, but commands change only this folder".into(),
        (false, false) => return "no limit".into(),
    }
    let base = config.base.is_some().then(|| "the base".to_owned());
    let more = [
        (&config.allow_edit, "to edit"),
        (&config.allow_read, "to read"),
    ]
    .into_iter()
    .filter(|(dirs, _)| !dirs.is_empty())
    .map(|(dirs, what)| format!("{} {what}", dirs.len()));
    let groups = (!config.groups.is_empty()).then(|| "its groups".into());
    let earlier = config.allow_recall.then(|| "its earlier sessions".into());
    let parts = base.into_iter().chain(more).chain(groups).chain(earlier);
    let mut parts: Vec<_> = parts.collect();
    match parts.pop() {
        None => "only this folder".into(),
        Some(last) if parts.is_empty() => format!("only this folder and {last}"),
        Some(last) => format!("only this folder, {} and {last}", parts.join(", ")),
    }
}

fn given(config: &NestConfig, home: &Path) -> Vec<(&'static str, String)> {
    let told = |what: &str, dirs: &[PathBuf]| -> Vec<_> {
        let names = dirs.iter().map(|dir| tilde(dir, home));
        names.map(|name| ("", format!("{what} {name}"))).collect()
    };
    // Commands held alone read as they would without it.
    let read = match config.confine {
        true => told("read", &config.allow_read),
        false => Vec::new(),
    };
    told("edit", &config.allow_edit)
        .into_iter()
        .chain(read)
        .collect()
}

/// One group on a line.
pub fn group(name: &str, folders: &Folders, home: &Path) -> String {
    format!("{name}: {}", group_folders(folders, home))
}

/// What may be changed, then what only read.
pub fn group_folders(folders: &Folders, home: &Path) -> String {
    let list = |dirs: &[PathBuf]| {
        let names: Vec<_> = dirs.iter().map(|dir| tilde(dir, home)).collect();
        names.join(", ")
    };
    match folders.read.is_empty() {
        true => list(&folders.edit),
        false => format!("{}; to read {}", list(&folders.edit), list(&folders.read)),
    }
}

pub fn parents(config: &NestConfig) -> &'static str {
    if config.inherit {
        "their CLAUDE.md is read"
    } else {
        "not read"
    }
}

/// Whose page it is, and the folder it works in.
pub fn heading(name: &str, nest: &Nest, home: &Path) -> String {
    let place = dim(tilde(nest.root(), home));
    format!("{} {}  {place}\n", accent("●"), accent(name))
}

/// The usual Claude's page: envai leaves it as it is, so only codeglance,
/// which envai keeps there, is checked.
pub fn usual_heading(name: &str) -> String {
    let said = dim("your usual Claude: envai checks only codeglance here");
    format!("{} {}  {said}\n", accent("●"), accent(name))
}

/// `github` is the GitHub user of the profile's own login, if it has one.
pub fn status(
    name: &str,
    nest: &Nest,
    record: &Record,
    account: &Account,
    github: Option<&str>,
    home: &Path,
    now: SystemTime,
) -> String {
    let mut facts = facts(record, account, now, home);
    let at = facts.iter().position(|(label, _)| *label == "Claude");
    let kept = ("Home", tilde(&nest.profile(), home));
    let github = github.map(|user| ("GitHub", format!("{user}, only this profile's")));
    let at = at.unwrap_or_default();
    facts.splice(at..at, [kept].into_iter().chain(github));
    page(heading(name, nest, home), facts, account)
}

/// There is nothing set in the usual one, and nothing for envai to set.
pub fn usual_status(name: &str, profile: &Path, account: &Account, home: &Path) -> String {
    let mut facts = who(account);
    facts.push(("Home", tilde(profile, home)));
    facts.push(("", usual("Claude")));
    page(
        format!("{} {}\n", accent("●"), accent(name)),
        facts,
        account,
    )
}

/// A profile envai only starts: how it is signed in, where it lives and
/// which folders use it.
pub fn plain_status(
    name: &str,
    title: &str,
    profile: &Path,
    login: Option<&str>,
    folders: &[&Path],
    home: &Path,
) -> String {
    let login = match login {
        Some(how) => good(format!("signed in with {how}")),
        None => bad("not signed in"),
    };
    let heading = format!("{} {} {}\n", accent("●"), accent(name), dim(title));
    let mut lines = vec![
        heading,
        row("Login", login),
        row("Home", tilde(profile, home)),
    ];
    for (n, folder) in folders.iter().enumerate() {
        let label = if n == 0 { "Folders" } else { "" };
        lines.push(row(label, tilde(folder, home)));
    }
    lines.join("\n")
}

fn page(heading: String, facts: Vec<(&'static str, String)>, account: &Account) -> String {
    let mut lines = vec![heading];
    for (label, value) in facts {
        let value = match label {
            "Account" if account.logged_in == Some(true) => good(value),
            "Account" if account.logged_in == Some(false) => bad(value),
            _ => value,
        };
        lines.push(row(label, value));
    }
    lines.join("\n")
}

const SUGGESTED: usize = 3;

/// Why envai starts nothing of `agent` here, what `agent` starts by itself,
/// and where there is a folder with a profile.
pub fn no_nest(agent: AgentKind, starts: &str, below: &[&Path], home: &Path) -> String {
    let command = agent.agent().command();
    let intro = format!(
        "no profile is set for this folder: {command} starts {starts} here, as it would without envai."
    );
    let nearest = match below.len() {
        0 => return format!("{intro} Choose one with envai use"),
        1 => "There is one below:",
        _ => "The nearest are below:",
    };
    let mut lines = vec![format!("{intro} {nearest}")];
    let shown = below.iter().take(SUGGESTED);
    lines.extend(shown.map(|root| format!("    cd {}", pasteable(root, home))));
    if below.len() > SUGGESTED {
        lines.push(format!(
            "  and {} more: envai list",
            below.len() - SUGGESTED
        ));
    }
    lines.push("  Or choose one for this folder with envai use".into());
    lines.join("\n")
}

/// Why `envai which` names no folder: envai does not stand in front of
/// `agent` here, whatever other folders it serves.
pub fn no_override(agent: AgentKind) -> String {
    let agent = agent.agent();
    format!(
        "no envai override for {} here: {} starts directly, as it would without envai",
        agent.title(),
        agent.command()
    )
}

/// How the person gets to this folder's Claude from now on.
pub fn start(root: &Path, typing: &Typing, home: &Path, agent: AgentKind) -> String {
    let place = tilde(root, home);
    let command = agent.agent().command();
    match typing {
        Typing::Works => format!("Type {} in {place} to start it", accent(command)),
        Typing::WorksInNewTerminals => {
            format!(
                "Open a new terminal and type {} in {place}",
                accent(command)
            )
        }
        Typing::OpensAnother => {
            let run = match agent.is_claude() {
                true => "envai run".to_string(),
                false => format!("envai run --agent {command}"),
            };
            format!(
                "Type {} in {place} to start it. Plain {command} opens your other one",
                accent(run)
            )
        }
    }
}

pub fn settings(config: &NestConfig, home: &Path) -> String {
    let longest = Key::ALL.iter().map(|key| key.name().len()).max();
    let width = longest.unwrap_or_default() + 2;
    let lines = Key::ALL.map(|key| {
        let value = config.shown(key, home);
        format!(
            "  {}{value}\n  {}",
            accent(format!("{:<width$}", key.name())),
            dim(format!("{:<width$}{}", "", key.help()))
        )
    });
    lines.join("\n")
}

/// Those that say more than a line stand apart from the rest.
pub fn findings(findings: &[Finding]) -> String {
    let mut told = String::new();
    let mut was_long = false;
    for (n, finding) in findings.iter().enumerate() {
        let is_long = finding.detail.lines().count() > 1;
        told.push_str(match (n, is_long || was_long) {
            (0, _) => "",
            (_, true) => "\n\n",
            (_, false) => "\n",
        });
        told.push_str(&told_of(finding));
        was_long = is_long;
    }
    told
}

fn told_of(finding: &Finding) -> String {
    let mark = match finding.verdict {
        Verdict::Good => good("✓"),
        Verdict::Attention => accent("!"),
        Verdict::Broken => bad("✗"),
    };
    let detail = finding.detail.lines();
    let detail = detail.map(|line| format!("\n  {}", dim(line)));
    format!("{mark} {}{}", finding.title, detail.collect::<String>())
}

pub fn ide(name: &str, said: &str) -> String {
    format!("{}  {said}", accent(name))
}

pub fn ide_set_up() -> &'static str {
    "now starts the Claude of the folder it has open. Reload its window"
}

pub fn ide_state(ide: &Ide) -> String {
    match &ide.state {
        State::Ready if ide.is_set_up() => "starts the Claude of the folder it has open".into(),
        State::Ready => "types claude into its terminal, which is the folder's one already".into(),
        State::Unset => "starts its own Claude".into(),
        State::Taken(other) => format!(
            "was told to start {}, and is left as it is",
            printable(other)
        ),
        State::Unreadable(why) => format!("is left as it is: {}", printable(why)),
    }
}

/// Said where a folder was just told its profile: there it does not hold yet.
pub fn ides_lacking(names: &[String]) -> String {
    let (start, own) = match names {
        [_] => ("starts", "its"),
        _ => ("start", "their"),
    };
    format!(
        "{} {start} {own} own Claude until you run {}",
        names.join(" and "),
        accent("envai ide")
    )
}

/// What nothing limits has nothing to explain.
pub fn unlimited(name: &str) -> String {
    format!("{name} is not confined: it may read and change whatever you may")
}

/// Where the sandbox holds the commands and nothing holds the rest.
pub fn only_commands_held(name: &str) -> String {
    format!(
        "{}. Only its commands are held: they change the folder it starts in and what \
         allow-edit gives",
        unlimited(name)
    )
}

pub fn why(name: &str, path: &Path, cwd: &Path, answer: &Answer, home: &Path) -> String {
    let path = tilde(path, home);
    let title = format!(
        "{}  {}",
        path,
        dim(format!("{name} in {}", tilde(cwd, home)))
    );
    let who = [
        ("Claude's tools", &answer.tools_read, &answer.tools_change),
        (
            "its commands",
            &answer.commands_read,
            &answer.commands_change,
        ),
    ];
    let lines = who.into_iter().flat_map(|(who, read, change)| {
        let lines = match read.may {
            true => vec![("read", read), ("change", change)],
            false => vec![("read", read)],
        };
        lines.into_iter().map(move |(what, verdict)| {
            let (mark, may) = match verdict.may {
                true => (good("✓"), "may"),
                false => (bad("✗"), "may not"),
            };
            let reason = reason(&verdict.why, verdict.may, home);
            format!("  {mark} {who} {may} {what} it: {}", dim(reason))
        })
    });
    let outside = answer.tools_read.why == Reason::NotAmongFolders;
    let hint = "A folder is opened by allow-read or allow-edit, or by a group";
    let hint = outside.then(|| dim(format!("  {hint}")).to_string());
    let lines: Vec<_> = iter::once(title).chain(lines).chain(hint).collect();
    lines.join("\n")
}

fn reason(why: &Reason, may: bool, home: &Path) -> String {
    let said = match why {
        Reason::Here if may => "the folder it starts in",
        Reason::AllowEdit(dir) => return format!("allow-edit {}", tilde(dir, home)),
        Reason::AllowRead(dir) => return format!("allow-read {}", tilde(dir, home)),
        Reason::Group(name, dir) => return format!("{}, in group {name}", tilde(dir, home)),
        Reason::Base => "the base, which profiles share",
        Reason::Earlier => "allow-recall: copies of earlier sessions, only to read",
        Reason::Profile => "a profile is shut, login and settings",
        Reason::GitHub => "the profile's own GitHub login, which commands only read",
        Reason::Started => "git, editors or Claude start it later, without the limits",
        Reason::Credentials => "a login is kept there",
        Reason::Builds => "builds need it",
        Reason::Passing => "what it writes in passing goes there",
        Reason::Shared => "other sessions use it too",
        Reason::Home => "your home is shut",
        Reason::OutsideHome => "outside your home",
        Reason::Here | Reason::NotAmongFolders => "outside the folders it works in",
    };
    said.into()
}
