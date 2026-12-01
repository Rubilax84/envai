use std::path::Path;

use crate::core::account::Account;
use crate::core::base::BaseContents;
use crate::core::config::{Key, NestConfig};
use crate::core::doctor::{Finding, Verdict};
use crate::core::fsutil::{pasteable, tilde};
use crate::core::nest::Nest;
use crate::core::registry::{Record, Registry};
use crate::core::typing::Typing;

use super::theme::{accent, bad, dim, good};

const LABEL: usize = 10;

fn row(label: &str, value: impl std::fmt::Display) -> String {
    format!("  {}{value}", dim(format!("{label:<LABEL$}")))
}

/// The facts of one folder, as label and value. The status page and the
/// dashboard show the same ones.
pub fn facts(
    record: &Record,
    account: Option<&Account>,
    home: &Path,
) -> Vec<(&'static str, String)> {
    let config = &record.config;
    let mut facts = vec![
        ("Account", account.map_or("checking".into(), Account::label)),
        ("Claude", version(record)),
        ("Base", config.get(Key::Base, home)),
    ];
    if let Some(plan) = account.and_then(Account::plan) {
        facts.insert(1, ("Plan", plan));
    }
    if let Some(base) = &config.base {
        facts.push(("", BaseContents::read(base).summary()));
    }
    facts.push(("Files", files(config).into()));
    facts.push(("Parents", parents(config).into()));
    facts
}

fn version(record: &Record) -> String {
    match &record.installed {
        Some(installed) => format!("{} ({})", installed.version, record.config.channel),
        None => "not installed".into(),
    }
}

pub fn files(config: &NestConfig) -> &'static str {
    if config.confine {
        "this folder and the base only"
    } else {
        "no limit"
    }
}

pub fn parents(config: &NestConfig) -> &'static str {
    if config.inherit {
        "their CLAUDE.md is read"
    } else {
        "not read"
    }
}

pub fn status(nest: &Nest, record: &Record, account: &Account, home: &Path) -> String {
    let mut lines = vec![
        format!("{} {}", accent("◡"), tilde(nest.root(), home)),
        String::new(),
    ];
    for (label, value) in facts(record, Some(account), home) {
        let value = match label {
            "Account" if account.logged_in => good(value),
            "Account" => bad(value),
            _ => value,
        };
        lines.push(row(label, value));
    }
    lines.join("\n")
}

pub fn list(registry: &Registry, home: &Path) -> String {
    if registry.nests.is_empty() {
        return "No folders yet. Run claude-nest init in the one you want.".into();
    }
    let width = registry
        .nests
        .keys()
        .map(|root| tilde(root, home).chars().count())
        .max()
        .unwrap_or(0);
    let lines = registry.nests.iter().map(|(root, record)| {
        let path = tilde(root, home);
        let pad = " ".repeat(width - path.chars().count());
        let base = record.config.base.as_ref().map_or(String::new(), |base| {
            format!("  base {}", tilde(base, home))
        });
        format!(
            "{} {path}{pad}  {}{}",
            accent("◡"),
            version(record),
            dim(base)
        )
    });
    lines.collect::<Vec<_>>().join("\n")
}

const SUGGESTED: usize = 3;

/// Why there is nothing to run here, and where there is.
pub fn no_nest(below: &[&Path], home: &Path) -> String {
    let intro = match below.len() {
        0 => {
            return "this folder has no nest. Run claude-nest init to install Claude into it"
                .into();
        }
        1 => "this folder has no nest. There is one below:",
        _ => "this folder has no nest. The nearest are below:",
    };
    let mut lines = vec![intro.to_owned()];
    let shown = below.iter().take(SUGGESTED);
    lines.extend(shown.map(|root| format!("    cd {}", pasteable(root, home))));
    if below.len() > SUGGESTED {
        lines.push(format!(
            "  and {} more: claude-nest list",
            below.len() - SUGGESTED
        ));
    }
    lines.push("  Or run claude-nest init to install Claude here".into());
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
            accent("claude-nest run")
        ),
    }
}

pub fn settings(config: &NestConfig, home: &Path) -> String {
    let lines = Key::ALL.map(|key| {
        let value = config.get(key, home);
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
