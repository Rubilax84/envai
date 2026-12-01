use std::path::{Path, PathBuf};

use crate::core::account::Account;
use crate::core::base::BaseContents;
use crate::core::config::{Key, NestConfig};
use crate::core::doctor::{Finding, Verdict};
use crate::core::fsutil::{pasteable, tilde};
use crate::core::nest::Nest;
use crate::core::registry::Record;
use crate::core::sites;
use crate::core::typing::Typing;

use super::theme::{accent, bad, dim, good};

const LABEL: usize = 10;

fn row(label: &str, value: impl std::fmt::Display) -> String {
    format!("  {}{value}", dim(format!("{label:<LABEL$}")))
}

/// The facts of one profile, as label and value.
pub fn facts(record: &Record, account: &Account, home: &Path) -> Vec<(&'static str, String)> {
    let mut facts = who(account);
    facts.extend(settings_facts(record, home));
    facts
}

fn who(account: &Account) -> Vec<(&'static str, String)> {
    let plan = account.plan().map(|plan| ("Plan", plan));
    let account = ("Account", account.label());
    [account].into_iter().chain(plan).collect()
}

pub const USUAL: &str = "Your usual Claude. envai leaves it as it is.";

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
    if config.confine {
        facts.extend(given(config, home));
    }
    if config.confine {
        facts.push(("Sites", sites(config)));
    }
    facts.push(("Parents", parents(config).into()));
    facts
}

/// What a setting is for, to a person who sees its name for the first time.
pub fn meaning(label: &str) -> Option<&'static str> {
    const MEANINGS: [(&str, &str); 5] = [
        (
            "Claude",
            "The version it runs. Usual is the one outside envai.",
        ),
        ("Base", "A folder of skills and rules that profiles share."),
        ("Files", "What Claude may read and change."),
        ("Sites", "What its commands may reach on the network."),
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
    if !config.confine {
        return "no limit".into();
    }
    let base = config.base.is_some().then(|| "the base".to_owned());
    let more = [
        (&config.allow_edit, "to edit"),
        (&config.allow_read, "to read"),
    ]
    .into_iter()
    .filter(|(dirs, _)| !dirs.is_empty())
    .map(|(dirs, what)| format!("{} {what}", dirs.len()));
    let mut parts: Vec<_> = base.into_iter().chain(more).collect();
    match parts.pop() {
        None => "only this folder".into(),
        Some(last) if parts.is_empty() => format!("only this folder and {last}"),
        Some(last) => format!("only this folder, {} and {last}", parts.join(", ")),
    }
}

fn sites(config: &NestConfig) -> String {
    match &config.allow_net {
        Some(sites) if !sites.is_empty() => format!("only {}", sites.join(", ")),
        sites => sites::show(sites),
    }
}

fn given(config: &NestConfig, home: &Path) -> Vec<(&'static str, String)> {
    let told = |what: &str, dirs: &[PathBuf]| -> Vec<_> {
        let names = dirs.iter().map(|dir| tilde(dir, home));
        names.map(|name| ("", format!("{what} {name}"))).collect()
    };
    let read = told("read", &config.allow_read);
    told("edit", &config.allow_edit)
        .into_iter()
        .chain(read)
        .collect()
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

pub fn status(name: &str, nest: &Nest, record: &Record, account: &Account, home: &Path) -> String {
    let mut facts = facts(record, account, home);
    let at = facts.iter().position(|(label, _)| *label == "Claude");
    let kept = ("Home", tilde(&nest.profile(), home));
    facts.insert(at.unwrap_or_default(), kept);
    page(heading(name, nest, home), facts, account)
}

/// There is nothing set in the usual one, and nothing for envai to set.
pub fn usual_status(name: &str, profile: &Path, account: &Account, home: &Path) -> String {
    let mut facts = who(account);
    facts.push(("Home", tilde(profile, home)));
    facts.push(("", USUAL.into()));
    page(
        format!("{} {}\n", accent("●"), accent(name)),
        facts,
        account,
    )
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

/// Why there is nothing to run here, and where there is.
pub fn no_nest(below: &[&Path], home: &Path) -> String {
    let intro = match below.len() {
        0 => {
            return "no profile is used in this folder. Choose one with envai use".into();
        }
        1 => "no profile is used in this folder. There is one below:",
        _ => "no profile is used in this folder. The nearest are below:",
    };
    let mut lines = vec![intro.to_owned()];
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

/// How the person gets to this folder's Claude from now on.
pub fn start(root: &Path, typing: &Typing, home: &Path) -> String {
    let place = tilde(root, home);
    match typing {
        Typing::Works => format!("Type {} in {place} to start it", accent("claude")),
        Typing::WorksInNewTerminals => {
            format!(
                "Open a new terminal and type {} in {place}",
                accent("claude")
            )
        }
        Typing::OpensAnother => format!(
            "Type {} in {place} to start it. Plain claude opens your other one",
            accent("envai run")
        ),
    }
}

pub fn settings(config: &NestConfig, home: &Path) -> String {
    let lines = Key::ALL.map(|key| {
        let value = config.shown(key, home);
        format!(
            "  {:<12}{value}\n  {}",
            accent(format!("{:<12}", key.name())),
            dim(format!("{:<12}{}", "", key.help()))
        )
    });
    lines.join("\n")
}

pub fn findings(findings: &[Finding]) -> String {
    let lines = findings.iter().map(|finding| {
        let mark = match finding.verdict {
            Verdict::Good => good("✓"),
            Verdict::Attention => accent("!"),
            Verdict::Broken => bad("✗"),
        };
        format!("{mark} {}\n  {}", finding.title, dim(&finding.detail))
    });
    lines.collect::<Vec<_>>().join("\n")
}
