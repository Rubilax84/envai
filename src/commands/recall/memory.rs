//! A derived view, rebuilt from the account-scoped, masked entries on demand.
//! No second store to invalidate when a transcript or folder mapping changes.
use anyhow::Result;
use clap::Args;
use serde::Serialize;
use std::collections::HashSet;
use std::time::SystemTime;

use super::scope;
use crate::commands::app::App;
use crate::core::agent::AgentKind;
use crate::core::recall::{self, Since, entry::EntryKind, words::words};
use crate::core::text::printable;

#[derive(Args)]
pub struct MemoryArgs {
    /// Search extracted statements by topic
    query: Vec<String>,
    /// Also rank recent statements without matching keywords using the local model
    #[arg(long, requires = "query")]
    related: bool,
    /// Include other folders in this account
    #[arg(long)]
    everywhere: bool,
    #[arg(long)]
    agent: Option<AgentKind>,
    /// Relative span or UTC date, as in recall
    #[arg(long)]
    since: Option<String>,
    #[arg(long, default_value_t = 15)]
    limit: usize,
    /// Maximum number of recent transcripts to scan
    #[arg(long, default_value_t = 40)]
    sessions: usize,
    #[arg(long)]
    json: bool,
}

#[derive(Serialize)]
struct Note {
    source: String,
    time: String,
    agent: &'static str,
    speaker: String,
    kind: &'static str,
    text: String,
    #[serde(skip)]
    matches: usize,
}

fn category(text: &str) -> Option<&'static str> {
    let lower = text.to_lowercase();
    let s = lower.trim_start_matches([' ', '*', '#', '-', '>']);
    if s.ends_with('?')
        || [
            "if ",
            "если ",
            "якщо ",
            "we haven't decided",
            "мы не решили",
        ]
        .iter()
        .any(|prefix| s.starts_with(prefix))
    {
        return None;
    }
    let has = |terms: &[&str]| terms.iter().any(|term| s.contains(term));
    if has(&[
        "we agreed",
        "agreement:",
        "agreed to",
        "договорённость:",
        "домовленість:",
        "договорились",
        "домовилися",
        "домовились",
        "согласовали",
        "узгодили",
    ]) {
        Some("agreement")
    } else if has(&[
        "we decided",
        "i decided",
        "we chose",
        "we switched to",
        "decision:",
        "architecture:",
        "решили ",
        "решение:",
        "архитектура:",
        "архітектура:",
        "выбрали ",
        "вирішили ",
        "обрали ",
        "рішення:",
    ]) {
        Some("decision")
    } else if has(&[
        "because ",
        "rationale:",
        "reason:",
        "потому что",
        "причина:",
        "так как ",
        "тому що",
        "оскільки ",
    ]) {
        Some("reason")
    } else {
        None
    }
}

pub fn run(app: &App, args: MemoryArgs) -> Result<()> {
    let since = args
        .since
        .as_deref()
        .map(|s| Since::parse(s, SystemTime::now()))
        .transpose()?;
    let homes = scope::homes_in_scope(app, &app.store.load()?, app.named_by_terminal().as_deref());
    let transcripts = scope::transcripts_of(app, &homes, args.everywhere);
    let mut files = transcripts.iter().filter(|t| {
        args.agent.is_none_or(|a| t.format == a.into())
            && since.as_ref().is_none_or(|s| s.may_hold(t))
    });
    let query = recall::mask::mask(&args.query.join(" "));
    let terms: HashSet<_> = words(&query).into_iter().collect();
    let mut notes = Vec::new();
    let mut unread = 0;
    for file in files.by_ref().take(args.sessions) {
        let Ok(entries) = file.read() else {
            unread += 1;
            continue;
        };
        let agent = AgentKind::ALL
            .into_iter()
            .find(|a| a.adapter().format == file.format)
            .map_or("unknown", |a| a.agent().command());
        for entry in entries {
            if matches!(entry.kind, EntryKind::Tool(_))
                || since.as_ref().is_some_and(|s| !s.keeps(&entry.time))
            {
                continue;
            }
            let mut code = false;
            for line in entry.text.lines().map(str::trim) {
                if line.starts_with("```") || line.starts_with("~~~") {
                    code = !code;
                    continue;
                }
                if code || line.is_empty() {
                    continue;
                }
                let Some(kind) = category(line) else { continue };
                let text = printable(&line.chars().take(500).collect::<String>());
                let matches = if terms.is_empty() {
                    0
                } else {
                    let tokens: HashSet<_> = words(&text).into_iter().collect();
                    terms.intersection(&tokens).count()
                };
                if !args.related && !query.trim().is_empty() && matches == 0 {
                    continue;
                }
                notes.push(Note {
                    source: printable(&format!("{}#{}", file.address, entry.number)),
                    time: printable(&entry.time),
                    agent,
                    speaker: entry.kind.label().to_owned(),
                    kind,
                    text,
                    matches,
                });
            }
        }
    }
    let remaining = files.count();
    notes.sort_by(|a, b| b.matches.cmp(&a.matches).then_with(|| b.time.cmp(&a.time)));
    let mut seen = HashSet::new();
    notes.retain(|n| seen.insert(n.text.to_lowercase()));
    let ranking = if query.trim().is_empty() {
        "recent"
    } else {
        if rerank(app, &query, &mut notes) {
            if args.related {
                notes.truncate(recall::fuse::RERANK_POOL);
            }
            "semantic"
        } else {
            notes.retain(|n| n.matches > 0);
            "keywords"
        }
    };
    notes.truncate(args.limit);
    let searched = printable(&homes.searched(app.home()));
    if args.json {
        println!(
            "{}",
            serde_json::json!({"scope": searched, "ranking": ranking, "unread": unread, "remaining":remaining, "candidates":notes})
        );
    } else {
        println!(
            "{searched}\nPossible decisions and reasons · {ranking} · verify with envai recall --show SOURCE"
        );
        if notes.is_empty() {
            println!("No matching statements found.");
        }
        for n in notes {
            println!(
                "{}  {}  {} {} · {}  {}",
                n.time, n.source, n.agent, n.speaker, n.kind, n.text
            );
        }
        if remaining + unread > 0 {
            println!("{remaining} older transcripts outside --sessions, {unread} unreadable");
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn rerank(app: &App, query: &str, notes: &mut [Note]) -> bool {
    let size = notes.len().min(recall::fuse::RERANK_POOL);
    if size == 0 {
        return false;
    }
    let Some(model) = recall::active_model::active(&app.paths.models_dir())
        .and_then(|a| envai_embed::Model::at(&a.dir))
    else {
        return false;
    };
    let Ok(q) = model.query(query) else {
        return false;
    };
    rank_by_similarity(&mut notes[..size], |text| {
        let v = model.passage(text).ok()?;
        Some(q.iter().zip(v).map(|(a, b)| a * b).sum())
    })
}

#[cfg(not(target_os = "macos"))]
fn rerank(_: &App, _: &str, _: &mut [Note]) -> bool {
    false
}

/// Finish scoring before touching the order so a failed embedding leaves
/// the keyword fallback intact.
#[cfg(any(target_os = "macos", test))]
fn rank_by_similarity(notes: &mut [Note], score: impl Fn(&str) -> Option<f32>) -> bool {
    let Some(scores): Option<Vec<_>> = notes
        .iter()
        .map(|n| score(&n.text).filter(|v| v.is_finite()))
        .collect()
    else {
        return false;
    };
    let order = recall::fuse::fuse(&scores, recall::fuse::MEANING_WEIGHT);
    let mut ranks = vec![0; order.len()];
    for (rank, index) in order.into_iter().enumerate() {
        ranks[index] = rank;
    }
    for i in 0..ranks.len() {
        while ranks[i] != i {
            let target = ranks[i];
            notes.swap(i, target);
            ranks.swap(i, target);
        }
    }
    true
}

#[test]
fn similarity_can_promote_a_related_note_and_falls_back_on_failure() {
    let note = |text: &str| Note {
        source: String::new(),
        time: String::new(),
        agent: "codex",
        speaker: "user".into(),
        kind: "decision",
        text: text.into(),
        matches: 0,
    };
    let mut notes = [note("one"), note("two"), note("three")];
    assert!(!rank_by_similarity(&mut notes, |s| (s != "three").then_some(0.8)));
    assert_eq!(notes[0].text, "one");
    assert!(rank_by_similarity(&mut notes, |s| Some(match s {
        "one" => 0.5,
        "two" => 0.1,
        _ => 0.95,
    })));
    assert_eq!(notes.map(|n| n.text), ["three", "one", "two"]);
}
