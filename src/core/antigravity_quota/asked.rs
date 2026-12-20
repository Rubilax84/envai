//! `agy usage --json`, asked and read. `agy` asks its own server with its
//! own login, which envai never reads. It is started outside any project,
//! keeps no log of it and is killed with all it started when its time is up.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;

use super::Source;
use crate::core::agent::Outside;
use crate::core::antigravity::{self, Antigravity, NO_LOG};
use crate::core::usage::Reported;
use crate::core::{bounded, utc};

/// The longest `agy` is waited for; it answers in two or three seconds.
const WAIT: Duration = Duration::from_secs(10);
/// The most of its answer that is read.
const PRINTED: usize = 256 * 1024;
/// Where it is started: no project's rules, servers or hooks are there.
const NOWHERE: &str = "/";
/// The longest name of a group that is kept.
const NAMED: usize = 24;

pub(super) struct Agy;

impl Source for Agy {
    /// Only the usual profile can be asked of: `agy` knows no other.
    fn windows(&self, profile: &Path) -> Option<Vec<Reported>> {
        let home = PathBuf::from(std::env::var_os("HOME")?);
        if profile != antigravity::usual_profile(&home) {
            return None;
        }
        let mut agy = Antigravity.at_work(profile, &home, Path::new(NOWHERE));
        agy.args([NO_LOG, "usage", "--json"]);
        let said = bounded::output_grouped(&mut agy, Stdio::null(), WAIT, PRINTED).ok()?;
        said.status.success().then(|| windows(&said.stdout))?
    }
}

#[derive(Deserialize)]
struct Said {
    command: Asked,
}

#[derive(Deserialize)]
struct Asked {
    data: Data,
}

#[derive(Deserialize)]
struct Data {
    groups: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    name: String,
    #[serde(default)]
    buckets: Vec<Bucket>,
}

#[derive(Deserialize)]
struct Bucket {
    #[serde(default)]
    window: String,
    remaining_fraction: Option<f64>,
    reset_time: Option<String>,
}

/// Every window told, the shorter of a group first; none when there is none.
fn windows(said: &[u8]) -> Option<Vec<Reported>> {
    let groups = serde_json::from_slice::<Said>(said)
        .ok()?
        .command
        .data
        .groups;
    let windows: Vec<_> = groups.into_iter().flat_map(of_group).collect();
    (!windows.is_empty()).then_some(windows)
}

fn of_group(group: Group) -> Vec<Reported> {
    let name = short(&group.name);
    let mut windows: Vec<_> = group
        .buckets
        .into_iter()
        .filter_map(|bucket| window(&name, bucket))
        .collect();
    windows.sort_by_key(|window| window.minutes.unwrap_or(u64::MAX));
    windows
}

/// `Gemini Models` is `Gemini`: every group is one of models.
fn short(name: &str) -> String {
    let name = name.trim();
    let bare = name
        .strip_suffix(" Models")
        .or_else(|| name.strip_suffix(" models"));
    bare.unwrap_or(name).chars().take(NAMED).collect()
}

fn window(group: &str, bucket: Bucket) -> Option<Reported> {
    let resets = bucket.reset_time.as_deref().and_then(moment);
    let left = bucket.remaining_fraction?;
    if !(0.0..=1.0).contains(&left) {
        return None;
    }
    Some(Reported {
        group: Some(group.to_owned()),
        minutes: match bucket.window.as_str() {
            "5h" => Some(300),
            "weekly" => Some(7 * 24 * 60),
            _ => None,
        },
        name: match bucket.window.is_empty() {
            true => "unknown".into(),
            false => bucket.window.chars().take(NAMED).collect::<String>().into(),
        },
        percent: used(left),
        resets,
    })
}

/// The whole percent used where `left` of one is left: 100 only when
/// nothing is, so a window that still answers never reads as full.
fn used(left: f64) -> f64 {
    match left <= 0.0 {
        true => 100.0,
        false => ((1.0 - left) * 100.0).round().min(99.0),
    }
}

/// Seconds of the Unix time; 1970 itself is how older `agy` said "never".
fn moment(text: &str) -> Option<u64> {
    let at = u64::try_from(utc::unix_seconds(utc::parse(text)?)).ok()?;
    (at > 0).then_some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(buckets: &str) -> Vec<u8> {
        format!(
            r#"{{"status":"SUCCESS","response":"x","command":{{"name":"usage","data":{{"groups":[{{"name":"Gemini Models","buckets":[{buckets}]}}]}}}}}}"#
        )
        .into_bytes()
    }

    fn one(bucket: &str) -> Option<Reported> {
        windows(&said(bucket)).map(|mut windows| windows.remove(0))
    }

    #[test]
    fn each_group_tells_its_windows_the_shorter_first_as_shares_used() {
        let body = br#"{"command":{"data":{"groups":[
            {"name":"Gemini Models","buckets":[
                {"window":"weekly","remaining_fraction":0.0097,"reset_time":"2026-12-20T11:14:03Z"},
                {"window":"5h","remaining_fraction":0.75,"reset_time":"2026-12-20T13:19:03Z"}]},
            {"name":"Claude and GPT models","buckets":[{"window":"weekly","remaining_fraction":1}]},
            {"name":"Empty"}]}}}"#;
        let told: Vec<_> = windows(body)
            .unwrap()
            .into_iter()
            .map(|w| (w.group.unwrap(), w.minutes, w.percent, w.resets))
            .collect();
        assert_eq!(
            told,
            [
                ("Gemini".into(), Some(300), 25.0, Some(1_797_772_743)),
                ("Gemini".into(), Some(10_080), 99.0, Some(1_797_765_243)),
                ("Claude and GPT".to_owned(), Some(10_080), 0.0, None),
            ]
        );
    }

    #[test]
    fn a_window_reads_full_only_when_nothing_is_left() {
        let reset = r#""reset_time":"2026-12-20T11:14:03Z""#;
        let percent = |left: &str| one(&format!(r#"{{"window":"5h",{left}{reset}}}"#));
        let percent = |left| percent(left).map(|w| w.percent);
        assert_eq!(percent(r#""remaining_fraction":0.0001,"#), Some(99.0));
        assert_eq!(percent(r#""remaining_fraction":0,"#), Some(100.0));
        assert_eq!(percent(""), None, "no share told is not a full window");
        assert_eq!(percent(r#""remaining_fraction":1.5,"#), None);
        assert_eq!(percent(r#""remaining_fraction":-0.1,"#), None);
    }

    #[test]
    fn a_window_of_another_length_keeps_its_name_and_1970_is_no_reset() {
        let daily = one(
            r#"{"window":"daily","remaining_fraction":0.5,"reset_time":"1970-01-01T00:00:00Z"}"#,
        )
        .unwrap();
        assert_eq!((&*daily.name, daily.minutes), ("daily", None));
        assert_eq!(daily.resets, None);
        let unnamed = one(r#"{"remaining_fraction":0.5}"#).unwrap();
        assert_eq!(&*unnamed.name, "unknown");
    }

    #[test]
    fn an_answer_of_another_shape_tells_nothing() {
        for body in ["", "not signed in", r#"{"status":"ERROR"}"#] {
            assert!(windows(body.as_bytes()).is_none(), "{body}");
        }
        assert!(windows(&said("")).is_none());
    }

    #[test]
    fn the_name_of_a_group_is_short() {
        assert_eq!(short(" Gemini Models "), "Gemini");
        assert_eq!(short("Claude and GPT models"), "Claude and GPT");
        assert_eq!(short("Other"), "Other");
        assert_eq!(short(&"x".repeat(90)).len(), NAMED);
    }

    #[test]
    fn a_profile_agy_does_not_use_is_not_asked_of() {
        assert!(Agy.windows(Path::new("/nowhere/else")).is_none());
    }
}
