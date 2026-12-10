//! Claude Code events for `envai recall --event`:
//! - `SessionStart` (`source: "compact"`): tells the session how to search its
//!   pre-compaction transcript.
//! - `SessionStart` (`source: "startup"` or `"resume"`): tells a session that
//!   earlier ones are searchable, a constant line: no transcript is read. The
//!   same entry answers every source, so only one of the two ever fires.
//! - `PostCompact`: keeps the masked compaction summary in envai's cache.
//! - `UserPromptSubmit`: on the first prompt after a compaction whose transcript
//!   reads, takes the kept summary and puts back the closest pre-compaction
//!   entries from the session's main transcript. The transcript is read only
//!   while a summary waits, once per compaction; a failed read keeps it waiting.
//! - `SubagentStart`: gives the subagent the past entries closest to its task
//!   (`subagent_start`).

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

use super::bm25::{self, Bag};
use super::handoff::SummaryHandoff;
use super::own_compaction;
use super::render;
use super::scope::address_of;
use super::subagent_start::{self, ScopeOf};
use super::transcript::{self, Entry};
use crate::core::hooks::{Event, Hooked, SETTINGS};
use crate::core::talks;

const SESSION_START: &str = "SessionStart";
const POST_COMPACT: &str = "PostCompact";
const USER_PROMPT_SUBMIT: &str = "UserPromptSubmit";
const SUBAGENT_START: &str = "SubagentStart";
const SOURCE_COMPACT: &str = "compact";
/// The sources of a session that starts with nothing of its own yet.
const SOURCES_FRESH: [&str; 2] = ["startup", "resume"];

/// What a fresh session is told, about 40 tokens.
const START_HINT: &str = "Earlier sessions of this account are searchable: \
    envai recall \"<words>\" lists matching entries (--everywhere for every folder); \
    envai recall --show <address> prints one whole. Do not grep transcripts.";
const AGENT_ID: &str = "agent_id";
/// How far a session's own compaction may lie before the moment a hook
/// asks about it: the boundary line and the hook are written moments apart,
/// in either order. A subagent's compaction finds the main session's last
/// one older than this, and says nothing.
const OWN_COMPACTION_SLACK: Duration = Duration::from_secs(120);

const QUERY_SECTIONS: usize = 2;
const QUERY_CHARS: usize = 1500;
const HITS_PER_QUERY: usize = 3;
const SNIPPET_CHARS: usize = 600;

const EVENTS: [Event; 4] = [
    (SESSION_START, None, Some(10)),
    (POST_COMPACT, None, Some(10)),
    (USER_PROMPT_SUBMIT, None, Some(10)),
    (SUBAGENT_START, None, Some(10)),
];

/// envai's entries in a Claude profile's `settings.json`.
pub const HOOKED: Hooked = Hooked {
    file: SETTINGS,
    program_name: "envai",
    word: "recall --event",
    events: &EVENTS,
    guarded: true,
};

/// Answers one Claude Code event, or returns `None` to leave it untouched.
/// `scope` lists what a recall in a profile reads, asked only at a subagent's start.
pub fn answer(
    event: &Value,
    claude_profiles: &[PathBuf],
    cache_dir: &Path,
    scope: ScopeOf<'_>,
) -> Option<Value> {
    match event["hook_event_name"].as_str()? {
        SESSION_START => {
            let text = match event["source"].as_str()? {
                SOURCE_COMPACT => after_compact(event, claude_profiles)?,
                source if SOURCES_FRESH.contains(&source) => START_HINT.to_owned(),
                _ => return None,
            };
            Some(context_output(SESSION_START, &text))
        }
        POST_COMPACT => {
            keep_summary(event, claude_profiles, cache_dir);
            None
        }
        USER_PROMPT_SUBMIT => {
            let text = put_back(event, claude_profiles, cache_dir)?;
            Some(context_output(USER_PROMPT_SUBMIT, &text))
        }
        SUBAGENT_START => {
            let path = Path::new(event["transcript_path"].as_str()?);
            let (parent, profile) = owned(path, claude_profiles)?;
            let text = subagent_start::recalled(event, &parent, &profile, cache_dir, scope)?;
            Some(context_output(SUBAGENT_START, &text))
        }
        _ => None,
    }
}

fn after_compact(event: &Value, claude_profiles: &[PathBuf]) -> Option<String> {
    if event[AGENT_ID].is_string() {
        return None;
    }
    let path = allowed(
        Path::new(event["transcript_path"].as_str()?),
        claude_profiles,
    )?;
    let recent = SystemTime::now().checked_sub(OWN_COMPACTION_SLACK)?;
    if !own_compaction::since(&path, recent).unwrap_or(false) {
        return None;
    }
    Some(format!(
        "Nothing from before the compaction is lost: the whole session is in {}. \
         Before working out again a command, a path, a number or a decision, look it up: \
         envai recall \"<what you need>\" lists the entries that match, \
         envai recall --show <address>#<n> prints one whole.",
        path.display()
    ))
}

/// Keeps a compaction's summary for the next prompt of the main session.
/// A subagent's compaction is its own: delivered, it would hand the main
/// session entries picked for another task. One that says so by `agent_id`
/// is not kept; one that does not is told apart in [`put_back`].
fn keep_summary(event: &Value, claude_profiles: &[PathBuf], cache_dir: &Path) {
    if event[AGENT_ID].is_string() {
        return;
    }
    let Some(raw) = event["transcript_path"].as_str() else {
        return;
    };
    let Some(path) = allowed(Path::new(raw), claude_profiles) else {
        return;
    };
    let Some(session) = session_key(event, &path) else {
        return;
    };
    if let Some(handoff) = SummaryHandoff::at(cache_dir, &session) {
        handoff.put(event["compact_summary"].as_str().unwrap_or_default());
    }
}

fn put_back(event: &Value, claude_profiles: &[PathBuf], cache_dir: &Path) -> Option<String> {
    if event[AGENT_ID].is_string() {
        return None;
    }
    let path = allowed(
        Path::new(event["transcript_path"].as_str()?),
        claude_profiles,
    )?;
    let address = address_of(&path)?;
    if address.agent.is_some() {
        return None;
    }
    let session = session_key(event, &path)?;
    let handoff = SummaryHandoff::at(cache_dir, &session)?;
    let summary = handoff.waiting()?;
    let kept = handoff.kept_at()?.checked_sub(OWN_COMPACTION_SLACK)?;
    // An unreadable transcript keeps the summary for the next prompt.
    if !own_compaction::since(&path, kept)? {
        handoff.clear();
        return None;
    }
    let entries = transcript::read(&path).ok()?;
    handoff.clear();
    let bags: Vec<Bag> = entries.iter().map(Entry::bag).collect();
    let bag_refs: Vec<&Bag> = bags.iter().collect();

    let mut seen = HashSet::new();
    let mut found = Vec::new();
    for query in queries(&summary) {
        let q_terms = bm25::query_terms(&query);
        for idx in bm25::top_k(&q_terms, &bag_refs, HITS_PER_QUERY) {
            let entry = &entries[idx];
            if seen.insert(entry.number) {
                found.push(entry);
            }
        }
    }
    if found.is_empty() {
        return None;
    }
    let snippets: Vec<String> = found
        .iter()
        .map(|entry| {
            format!(
                "{address}#{}  {}  {}\n{}",
                entry.number,
                entry.time,
                entry.kind.label(),
                render::cut(&entry.text, SNIPPET_CHARS),
            )
        })
        .collect();
    Some(format!(
        "The entries from before the compaction closest to the work in flight; \
         `envai recall --show <address>#<n>` prints one whole.\n\n{}",
        snippets.join("\n\n")
    ))
}

fn allowed(path: &Path, claude_profiles: &[PathBuf]) -> Option<PathBuf> {
    owned(path, claude_profiles).map(|(real, _)| real)
}

/// The real path of a transcript under one of `claude_profiles`, and that profile.
fn owned(path: &Path, claude_profiles: &[PathBuf]) -> Option<(PathBuf, PathBuf)> {
    if path.extension().and_then(|e| e.to_str()) != Some("jsonl") {
        return None;
    }
    let real = fs::canonicalize(path).ok()?;
    if !real.is_file() || real.extension().and_then(|e| e.to_str()) != Some("jsonl") {
        return None;
    }
    let profile = claude_profiles.iter().find(|profile| {
        fs::canonicalize(profile.join(talks::KEPT_IN))
            .is_ok_and(|projects| real.starts_with(&projects))
    })?;
    Some((real, profile.clone()))
}

fn session_key(event: &Value, path: &Path) -> Option<String> {
    event["session_id"]
        .as_str()
        .filter(|s| !s.trim().is_empty())
        .map(str::to_owned)
        .or_else(|| path.file_stem()?.to_str().map(str::to_owned))
}

/// The last sections of the summary, each cut short; without headings, its end.
/// A heading starts with `#` or `N. ` unindented: an indented `3.` is an item.
fn queries(summary: &str) -> Vec<String> {
    let mut sections: Vec<String> = vec![String::new()];
    for line in summary.lines() {
        if is_heading(line) {
            sections.push(String::new());
        }
        let section = sections.last_mut().expect("never empty");
        section.push_str(line);
        section.push('\n');
    }
    sections.retain(|section| !section.trim().is_empty());
    let last = sections.len().saturating_sub(QUERY_SECTIONS);
    sections[last..]
        .iter()
        .map(|section| section.chars().take(QUERY_CHARS).collect())
        .collect()
}

fn is_heading(line: &str) -> bool {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    line.starts_with('#') || (digits > 0 && line[digits..].starts_with(". "))
}

fn context_output(event: &str, text: &str) -> Value {
    json!({
        "hookSpecificOutput": {
            "hookEventName": event,
            "additionalContext": text,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heading_and_queries_take_last_two_sections() {
        for h in ["# Work", "## Next", "8. Current Work:", "12. Next step"] {
            assert!(is_heading(h), "{h}");
        }
        for not_h in [
            "  12. Next",
            " # indented",
            "8.5 percent",
            "1.",
            "- 1. item",
            "",
        ] {
            assert!(!is_heading(not_h), "{not_h}");
        }
        let summary = "intro\n1. Request:\n ask\n2. Work:\n doing\n3. Next:\n then";
        assert_eq!(
            queries(summary),
            ["2. Work:\n doing\n", "3. Next:\n then\n"]
        );
        assert_eq!(queries("no headings at all"), ["no headings at all\n"]);
        let long = "a".repeat(QUERY_CHARS + 50);
        assert_eq!(queries(&long)[0].chars().count(), QUERY_CHARS);
    }

    /// A prompt whose transcript cannot be read leaves the summary waiting; the
    /// first prompt that reads it puts entries back and clears it.
    #[cfg(unix)]
    #[test]
    fn the_summary_waits_until_the_transcript_reads() {
        use std::os::unix::fs::PermissionsExt;
        let profile = tempfile::tempdir().unwrap();
        let cache = tempfile::tempdir().unwrap();
        let folder = profile
            .path()
            .join(talks::KEPT_IN)
            .join("-Users-someone-app");
        fs::create_dir_all(&folder).unwrap();
        let path = folder.join("1a2b3c4d.jsonl");
        let line = json!({"type": "user", "timestamp": "2026-12-03T10:00:00Z",
            "message": {"role": "user", "content": "deploy_port_7419 notes"}});
        let now = format!(
            "{}Z",
            crate::core::utc::written(std::time::SystemTime::now())
        );
        let boundary = json!({"type": "system", "subtype": "compact_boundary", "timestamp": now});
        fs::write(&path, format!("{line}\n{boundary}\n")).unwrap();
        let profiles = [profile.path().to_path_buf()];
        let event = |name: &str| {
            json!({"hook_event_name": name, "session_id": "1a2b3c4d",
                "transcript_path": path, "compact_summary": "1. Work:\n deploy_port_7419"})
        };
        let prompt = event(USER_PROMPT_SUBMIT);
        let none = |_: &Path| Vec::new();
        assert!(answer(&event(POST_COMPACT), &profiles, cache.path(), &none).is_none());
        let waiting = SummaryHandoff::at(cache.path(), "1a2b3c4d").unwrap();

        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
        assert!(answer(&prompt, &profiles, cache.path(), &none).is_none());
        assert!(
            waiting.path().exists(),
            "a failed read must keep the summary"
        );

        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        let reply = answer(&prompt, &profiles, cache.path(), &none).unwrap();
        let context = reply["hookSpecificOutput"]["additionalContext"].as_str();
        assert!(context.unwrap().contains("deploy_port_7419"), "{reply}");
        assert!(!waiting.path().exists(), "a used summary is cleared");
        assert!(answer(&prompt, &profiles, cache.path(), &none).is_none());
    }
}
