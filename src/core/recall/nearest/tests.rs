use std::fs;
use std::path::Path;
use std::time::SystemTime;

use serde_json::json;

use super::*;
use crate::core::recall::format::Format;
use crate::core::recall::scope::Address;

const BEFORE: &str = "2026-12-03 11:58";

fn transcript(dir: &Path, session: &str, lines: &[(&str, &str)]) -> TranscriptRef {
    let path = dir.join(format!("{session}.jsonl"));
    let body: String = lines
        .iter()
        .map(|(ts, text)| {
            let line = json!({"type": "user", "timestamp": ts, "message": {"content": text}});
            format!("{line}\n")
        })
        .collect();
    fs::write(&path, body).unwrap();
    TranscriptRef {
        path,
        profile: dir.to_path_buf(),
        modified: SystemTime::now(),
        address: Address {
            session: session.into(),
            agent: None,
        },
        format: Format::Claude,
    }
}

fn near(limit: usize) -> Near {
    Near {
        limit,
        terms: 32,
        min_cover: 0.45,
        before: BEFORE.into(),
        recent: 10,
        budget: Duration::from_secs(5),
    }
}

/// A history where every entry shares the common words, and one names the relay.
fn history(dir: &Path) -> Vec<TranscriptRef> {
    let common = "please check the build and run the tests again";
    let mut lines: Vec<(&str, String)> = (0..12)
        .map(|i| ("2026-12-03T09:00:00Z", format!("{common} round {i}")))
        .collect();
    lines.push((
        "2026-12-03T09:30:00Z",
        "the relay daemon listens on deploy_port_7419 behind the gateway".into(),
    ));
    lines.push((
        "2026-12-03T11:58:00Z",
        "young: relay daemon deploy_port_7419 gateway".into(),
    ));
    let refs: Vec<(&str, &str)> = lines.iter().map(|(t, s)| (*t, s.as_str())).collect();
    vec![
        transcript(dir, "aaaa1111", &refs[..6]),
        transcript(dir, "bbbb2222", &refs[6..]),
    ]
}

#[test]
fn the_entry_holding_the_task_s_specific_words_is_found_under_its_address() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::new(dir.path().join("cache"));
    let task = "wire the relay daemon to deploy_port_7419 behind the gateway, check the build";
    let hits = nearest(&history(dir.path()), &cache, task, &near(5));
    assert_eq!(hits.len(), 1, "{hits:?}");
    assert_eq!(hits[0].address.session, "bbbb2222");
    assert_eq!(hits[0].number, 7);
    assert!(hits[0].snippet.contains("deploy_port_7419"), "{hits:?}");
}

#[test]
fn entries_from_the_cutoff_minute_on_are_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::new(dir.path().join("cache"));
    let task = "young relay daemon deploy_port_7419 gateway";
    let mut late = near(5);
    late.before = "2026-12-03 11:59".into();
    let hits = nearest(&history(dir.path()), &cache, task, &late);
    assert!(
        hits.iter().any(|h| h.snippet.starts_with("young")),
        "{hits:?}"
    );
    let hits = nearest(&history(dir.path()), &cache, task, &near(5));
    assert!(
        !hits.iter().any(|h| h.snippet.starts_with("young")),
        "{hits:?}"
    );
}

#[test]
fn a_task_sharing_only_common_words_finds_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::new(dir.path().join("cache"));
    let task = "bake rye bread, check the oven and run the timer round again";
    assert!(nearest(&history(dir.path()), &cache, task, &near(5)).is_empty());
    let mut loose = near(5);
    loose.min_cover = 0.0;
    let found = nearest(&history(dir.path()), &cache, task, &loose);
    assert!(
        !found.is_empty(),
        "without the threshold the same task finds noise"
    );
}

#[test]
fn the_limit_holds_and_best_comes_first() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::new(dir.path().join("cache"));
    let refs = [transcript(
        dir.path(),
        "cccc3333",
        &[
            ("2026-12-03T09:00:00Z", "relay daemon gateway"),
            ("2026-12-03T09:01:00Z", "relay daemon gateway beacon"),
            ("2026-12-03T09:02:00Z", "relay"),
            ("2026-12-03T09:03:00Z", "unrelated words entirely here"),
            ("2026-12-03T09:04:00Z", "relay daemon beacon"),
        ],
    )];
    let task = "relay daemon gateway beacon";
    let hits = nearest(&refs, &cache, task, &near(2));
    let numbers: Vec<usize> = hits.iter().map(|h| h.number).collect();
    assert_eq!(numbers, [2, 1]);
    let all = nearest(&refs, &cache, task, &near(5));
    let numbers: Vec<usize> = all.iter().map(|h| h.number).collect();
    assert_eq!(numbers, [2, 1, 5], "the lone `relay` holds too little");
    assert!(nearest(&refs, &cache, task, &near(0)).is_empty());
    assert!(nearest(&refs, &cache, "  the and of  ", &near(5)).is_empty());
    assert!(nearest(&[], &cache, task, &near(5)).is_empty());
}
