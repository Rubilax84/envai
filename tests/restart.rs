//! A Claude goes on as it started: what a restart would run instead.

mod support;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use envai::core::agent::AgentKind;
use envai::core::config::NestConfig;
use envai::core::identity::Identity;
use envai::core::install::{Installed, Stamp};
use envai::core::profile::{Kind, Profile};
use envai::core::registry::Record;
use envai::core::release::{Channel, Version};
use envai::core::sessions::{Processes, Session, live, to_restart};
use envai::ui::listing;
use support::*;

fn v(raw: &str) -> Version {
    raw.parse().unwrap()
}

fn record(installed: Option<&str>, channel: Channel) -> Record {
    Record {
        agent: AgentKind::Claude,
        config: NestConfig {
            channel,
            ..Default::default()
        },
        installed: installed.map(|version| Installed {
            version: v(version),
            sha256: String::new(),
            stamp: Stamp {
                size: 0,
                inode: 0,
                ctime: 0,
                ctime_nanos: 0,
            },
        }),
    }
}

#[test]
fn the_next_start_runs_the_usual_version_where_a_profile_follows_it() {
    let usual = v("2.1.335");
    let follows = record(Some("2.1.333"), Channel::Usual);
    assert_eq!(follows.next_version(Some(&usual)), Some(usual.clone()));
    let up_to_date = record(Some("2.1.335"), Channel::Usual);
    assert_eq!(up_to_date.next_version(Some(&usual)), Some(usual.clone()));
    assert_eq!(
        follows.next_version(None),
        Some(v("2.1.333")),
        "no usual Claude to follow"
    );
    let pinned = record(Some("2.1.330"), Channel::Pinned(v("2.1.330")));
    assert_eq!(pinned.next_version(Some(&usual)), Some(v("2.1.330")));
    let fresh = record(None, Channel::Usual);
    assert_eq!(fresh.next_version(Some(&usual)), Some(usual.clone()));
    let unknown = record(None, Channel::Stable);
    assert_eq!(
        unknown.next_version(Some(&usual)),
        None,
        "known only once installed"
    );
}

fn profile(record: Option<Record>) -> Profile {
    Profile {
        agent: AgentKind::Claude,
        name: "work".into(),
        kind: Kind::Found,
        home: "/Users/x/.claude-work".into(),
        identity: Identity::default(),
        record,
        folders: Default::default(),
        is_default: false,
    }
}

#[test]
fn a_profile_without_a_record_runs_the_usual_claude() {
    let usual = v("2.1.335");
    assert_eq!(
        profile(None).next_version(Some(&usual)),
        Some(usual.clone())
    );
    let pinned = record(Some("2.1.330"), Channel::Pinned(v("2.1.330")));
    assert_eq!(
        profile(Some(pinned)).next_version(Some(&usual)),
        Some(v("2.1.330"))
    );
}

fn session(version: Option<&str>, from: Option<&'static str>) -> Session {
    Session {
        id: "s".into(),
        folder: "/w/app".into(),
        since: 0,
        status: None,
        from,
        version: version.map(v),
        restarts_into: None,
    }
}

#[test]
fn a_restart_is_offered_only_for_another_claude_than_the_one_that_runs() {
    let next = v("2.1.335");
    let old = session(Some("2.1.333"), None);
    assert_eq!(old.restart_for(Some(&next)), Some(&next));
    let newer = session(Some("2.1.336"), None);
    assert_eq!(
        newer.restart_for(Some(&next)),
        Some(&next),
        "a pinned older one too"
    );
    assert_eq!(
        session(Some("2.1.335"), None).restart_for(Some(&next)),
        None
    );
    assert_eq!(old.restart_for(None), None, "nothing known of the next");
    assert_eq!(
        session(None, None).restart_for(Some(&next)),
        None,
        "nothing known of this"
    );
    let app = session(Some("2.1.333"), Some("desktop app"));
    assert_eq!(
        app.restart_for(Some(&next)),
        None,
        "an app starts the Claude it carries"
    );
}

#[test]
fn each_profile_s_sessions_are_told_their_own_next_claude() {
    let homes = [
        PathBuf::from("/a"),
        PathBuf::from("/b"),
        PathBuf::from("/c"),
    ];
    let live = BTreeMap::from([
        (
            homes[0].clone(),
            vec![
                session(Some("2.1.333"), None),
                session(Some("2.1.335"), None),
            ],
        ),
        (homes[1].clone(), vec![session(Some("2.1.333"), None)]),
        (homes[2].clone(), vec![session(Some("2.1.333"), None)]),
    ]);
    let next = |home: &Path| match home.to_str() {
        Some("/a") => Some(v("2.1.335")),
        Some("/b") => Some(v("2.1.330")),
        _ => None,
    };
    let told = to_restart(live, next);
    let into = |home: &Path, n: usize| told[home][n].restarts_into.clone();
    assert_eq!(into(&homes[0], 0), Some(v("2.1.335")));
    assert_eq!(into(&homes[0], 1), None);
    assert_eq!(into(&homes[1], 0), Some(v("2.1.330")));
    assert_eq!(into(&homes[2], 0), None);
}

#[test]
fn the_restart_says_what_runs_and_what_would() {
    let mut old = session(Some("2.1.333"), None);
    assert_eq!(listing::restart(&old), None, "nothing to restart for");
    old.restarts_into = Some(v("2.1.335"));
    assert_eq!(
        listing::restart(&old).unwrap(),
        "runs 2.1.333, restart for 2.1.335"
    );
    let unknown = Session {
        version: None,
        ..old
    };
    assert_eq!(listing::restart(&unknown), None);
}

/// Every number runs, each process started before any session.
struct Everyone;

impl Processes for Everyone {
    fn started(&self, numbers: &[u32]) -> BTreeMap<u32, String> {
        let first = "Thu Jan  1 00:00:00 1970";
        numbers.iter().map(|n| (*n, first.to_owned())).collect()
    }
}

#[test]
fn the_version_a_session_names_is_read_and_a_strange_one_is_not_believed() {
    let world = World::new();
    let said = |pid: u32, version: &str| {
        let session = format!(
            r#"{{"pid":{pid},"sessionId":"s{pid}","cwd":"/w","startedAt":{pid}{version}}}"#
        );
        world.write(&format!("p/sessions/{pid}.json"), &session);
    };
    said(1, r#","version":"2.1.333""#);
    said(2, r#","version":"2.1.333; rm -rf""#);
    said(3, r#","version":2"#);
    said(4, "");
    let home = world.home.join("p");
    let found = live([home.as_path()].into_iter(), &Everyone);
    let versions: Vec<_> = found[&home].iter().map(|s| s.version.clone()).collect();
    assert_eq!(
        versions,
        [Some(v("2.1.333")), None, None, None],
        "every session is still there"
    );
}
