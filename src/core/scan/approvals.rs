//! The commands a person told Codex not to ask about again, each kept by
//! Codex as a line of the `rules` of its profile. Such a line runs nothing
//! and no agent reads it as instructions, so a prompt in it is no request:
//! its words alone are told of, not a reason to move the file away.

use std::path::Path;

use super::checks::Hit;
use super::named::Bases;
use super::rules::{Rule, Severity, TEXT};
use super::{HITS, agent_call, visible};

/// What a rule found, and where.
type Found = (&'static Rule, Hit);

/// Whether `path` is in the `rules` of the agent's own profile, as Codex
/// writes it; never one a project brings.
pub fn kept_in(path: &Path, bases: &Bases) -> bool {
    let own = |dir: &&std::path::PathBuf| bases.project.as_ref() != Some(*dir);
    let rules = path.extension().is_some_and(|ending| ending == "rules");
    let mut profiles = bases.dirs.iter().filter(own);
    rules && profiles.any(|dir| path.parent() == Some(&dir.join("rules")))
}

/// Weighs `hits`, found in the `text` of such a file. A rule tells of its
/// first few lines only: where approvals took them all, `read` reads the
/// text without them, so that they hide no danger after them.
pub fn weigh(hits: &mut Vec<Found>, text: &str, read: impl Fn(&str) -> Vec<Found>) {
    let lines: Vec<&str> = text.lines().collect();
    let at = |line: usize| lines.get(line.saturating_sub(1)).copied().unwrap_or("");
    let mut lighter = 0;
    for (rule, hit) in hits.iter_mut() {
        if is_armed(rule) && by_its_words(at(hit.line)) {
            *rule = lighter_of(rule);
            lighter += 1;
        }
    }
    if lighter < HITS {
        return;
    }
    let others = lines.iter().map(|line| match by_its_words(line) {
        true => "\n".to_owned(),
        false => format!("{line}\n"),
    });
    // Every line this rule told of is lighter now, so none is told twice.
    let mut hidden = read(&others.collect::<String>());
    hidden.retain(|(rule, _)| is_armed(rule));
    hits.extend(hidden);
}

fn is_armed(rule: &Rule) -> bool {
    rule.id == agent_call::RULE && rule.severity == Severity::Danger
}

/// Whether `line` is one whole approval that leaves the agent's asking on:
/// what it drives is told of by its words alone.
fn by_its_words(line: &str) -> bool {
    let line = visible(line.trim()).to_ascii_lowercase();
    line.starts_with("prefix_rule(") && line.ends_with(')') && !agent_call::asking_off(&line)
}

/// The caution of the same name as `rule`.
fn lighter_of(rule: &'static Rule) -> &'static Rule {
    let mut each = TEXT.iter().map(|checked| &checked.rule);
    each.find(|each| each.id == rule.id && each.severity == Severity::Caution)
        .unwrap_or(rule)
}
