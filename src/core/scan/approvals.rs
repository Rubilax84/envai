//! The commands a person told Codex not to ask about again, each kept by
//! Codex as a line of the `rules` of its profile. Such a line runs nothing
//! and no agent reads it as instructions, so a prompt in it is no request:
//! its words alone are told of, not a reason to move the file away.

use std::path::Path;

use super::named::Bases;
use super::rules::{Rule, Severity, TEXT};
use super::{agent_call, visible};

/// Whether `path` is in the `rules` of the agent's own profile, as Codex
/// writes it; never one a project brings.
pub fn kept_in(path: &Path, bases: &Bases) -> bool {
    let own = |dir: &&std::path::PathBuf| bases.project.as_ref() != Some(*dir);
    let rules = path.extension().is_some_and(|ending| ending == "rules");
    let mut profiles = bases.dirs.iter().filter(own);
    rules && profiles.any(|dir| path.parent() == Some(&dir.join("rules")))
}

/// What `rule`, which fired on `line` of such a file, weighs there.
pub fn weighed(rule: &'static Rule, line: &str) -> &'static Rule {
    let line = visible(line.trim()).to_ascii_lowercase();
    let approval = line.starts_with("prefix_rule(") && line.ends_with(')');
    let by_its_words = rule.id == agent_call::RULE && !agent_call::asking_off(&line);
    if !approval || !by_its_words {
        return rule;
    }
    let mut lighter = TEXT.iter().map(|checked| &checked.rule);
    lighter
        .find(|each| each.id == rule.id && each.severity == Severity::Caution)
        .unwrap_or(rule)
}
