//! The rows of a profile's table of sessions: the ones at work, then the
//! newest it had. Built from what the loop already holds, so drawing reads
//! no file and runs no process.

use std::path::Path;
use std::time::{Duration, SystemTime};

use super::Seen;
use crate::core::agent::AgentKind;
use crate::core::fsutil::tilde;
use crate::core::profile::Profile;
use crate::core::sessions::Session;
use crate::core::talks::{Talk, has_history, label};
use crate::ui::ago;
use crate::ui::listing;

/// A session with no message in it yet, or one whose conversation is not
/// found.
pub(super) const UNTITLED: &str = "untitled";
const LOOKING: &str = "Looking for its conversations…";
const NO_SESSIONS: &str = "No conversations kept for this profile yet";
const NO_SESSIONS_AT_ALL: &str = "No conversations kept yet";
/// Sessions of a terminal; the others say which app they run in.
const TERMINAL: &str = "terminal";
/// The app of a conversation that is not running: nothing says.
const UNKNOWN_APP: &str = "—";
/// So many rows at most, as many as the loop keeps.
pub(super) const MOST: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SessionRow {
    pub running: bool,
    /// `now`, `4 h`: since it last wrote, or since it started.
    pub age: String,
    pub title: String,
    pub folder: String,
    pub app: &'static str,
    /// The session this envai was started from.
    pub current: bool,
}

/// A Claude goes on as it started however the one on disk changes: each
/// session that runs an older one says so, once.
pub(super) fn restarts(seen: &Seen, profile: &Profile) -> Vec<String> {
    let mut said: Vec<String> = seen
        .running(&profile.home)
        .iter()
        .filter_map(listing::restart)
        .collect();
    said.dedup();
    said
}

/// Were its conversations not looked for yet? Never so for an agent whose
/// conversations envai does not list.
fn are_looked_for(seen: &Seen, profile: &Profile) -> bool {
    has_history(profile.agent) && !seen.recent.contains_key(&profile.home)
}

/// Said where it has no session to list.
pub(super) fn why_none(seen: &Seen, profile: &Profile) -> &'static str {
    match are_looked_for(seen, profile) {
        true => LOOKING,
        false => NO_SESSIONS,
    }
}

/// The same where the sessions of all of them are listed.
pub(super) fn why_none_of_all(seen: &Seen, profiles: &[Profile]) -> &'static str {
    match profiles.iter().any(|profile| are_looked_for(seen, profile)) {
        true => LOOKING,
        false => NO_SESSIONS_AT_ALL,
    }
}

/// The running first, each group newest first.
pub(super) fn of(seen: &Seen, profile: &Profile, home: &Path) -> Vec<SessionRow> {
    let rows = timed(seen, profile, home).into_iter();
    rows.map(|(_, row)| row).collect()
}

/// The `most` last written to of all the `profiles`' own, the newest first,
/// each with the place of its profile among them.
pub(super) fn of_all(
    seen: &Seen,
    profiles: &[Profile],
    home: &Path,
    most: usize,
) -> Vec<(usize, SessionRow)> {
    let mut rows: Vec<_> = profiles
        .iter()
        .enumerate()
        .flat_map(|(n, profile)| {
            let rows = timed(seen, profile, home).into_iter();
            rows.map(move |(at, row)| (at, n, row))
        })
        .collect();
    rows.sort_by_key(|(at, ..)| std::cmp::Reverse(*at));
    rows.truncate(most);
    rows.into_iter().map(|(_, n, row)| (n, row)).collect()
}

/// The rows of `of`, each with when it last wrote or, where nothing tells
/// that, when it started.
fn timed(seen: &Seen, profile: &Profile, home: &Path) -> Vec<(SystemTime, SessionRow)> {
    let talks = seen
        .recent
        .get(&profile.home)
        .map_or(&[][..], Vec::as_slice);
    let at_work = seen.running(&profile.home);
    // The others list no history either: what is found of them is what runs.
    let told_by_id = has_history(profile.agent);
    let is_current = |id: &str| !id.is_empty() && seen.this_session.as_deref() == Some(id);
    let mut running: Vec<(SystemTime, SessionRow)> = at_work
        .iter()
        .map(|session| {
            let talk = match told_by_id {
                true => talk_of(session, talks),
                false => talk_in_its_folder(session, at_work, talks),
            };
            let at = talk.map_or_else(|| started(session), |talk| talk.when);
            let row = SessionRow {
                running: true,
                age: ago::short(at, seen.now),
                title: match talk {
                    Some(talk) => talk.title.clone(),
                    None if profile.agent == AgentKind::Codex => {
                        label(&session.folder, &session.id)
                    }
                    None => UNTITLED.into(),
                },
                folder: tilde(&session.folder, home),
                app: session.from.unwrap_or(TERMINAL),
                current: is_current(&session.id),
            };
            (at, row)
        })
        .collect();
    running.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    let is_stopped = |talk: &&Talk| told_by_id && !at_work.iter().any(|s| talk_is(s, talk));
    let stopped = talks.iter().filter(is_stopped).map(|talk| {
        let row = SessionRow {
            running: false,
            age: ago::short(talk.when, seen.now),
            title: talk.title.clone(),
            folder: tilde(&talk.folder, home),
            app: UNKNOWN_APP,
            current: is_current(&talk.id),
        };
        (talk.when, row)
    });
    running.into_iter().chain(stopped).take(MOST).collect()
}

fn talk_is(session: &Session, talk: &Talk) -> bool {
    !session.id.is_empty() && session.id == talk.id
}

fn talk_of<'a>(session: &Session, talks: &'a [Talk]) -> Option<&'a Talk> {
    talks.iter().find(|talk| talk_is(session, talk))
}

/// The conversation last written to in the folder of a session that tells no
/// id, since it began. Of two sessions in one folder nothing says which is
/// whose, so neither is named.
fn talk_in_its_folder<'a>(
    session: &Session,
    at_work: &[Session],
    talks: &'a [Talk],
) -> Option<&'a Talk> {
    let in_it = at_work.iter().filter(|s| s.folder == session.folder);
    let is_alone = in_it.count() == 1;
    let since = started(session);
    let own = |talk: &&Talk| talk.folder == session.folder && talk.when >= since;
    let talks = talks.iter().filter(own);
    talks.max_by_key(|talk| talk.when).filter(|_| is_alone)
}

fn started(session: &Session) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(session.since)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::core::identity::Identity;
    use crate::core::profile::Kind;

    const NOW: u64 = 1_800_000_000;
    const HOME: &str = "/Users/x";

    fn at(secs_ago: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(NOW - secs_ago)
    }

    fn profile() -> Profile {
        Profile {
            agent: AgentKind::Claude,
            name: "work".into(),
            kind: Kind::Found,
            home: PathBuf::from("/Users/x/.claude-work"),
            identity: Identity::default(),
            record: None,
            folders: Default::default(),
            is_default: false,
        }
    }

    fn talk(id: &str, title: &str, folder: &str, secs_ago: u64) -> Talk {
        Talk {
            id: id.into(),
            folder: PathBuf::from(folder),
            title: title.into(),
            when: at(secs_ago),
        }
    }

    fn session(id: &str, folder: &str, secs_ago: u64, from: Option<&'static str>) -> Session {
        Session {
            id: id.into(),
            folder: PathBuf::from(folder),
            since: (NOW - secs_ago) * 1000,
            status: None,
            from,
            version: None,
            restarts_into: None,
        }
    }

    fn seen(live: Vec<Session>, recent: Vec<Talk>) -> Seen {
        let mut seen = Seen::new();
        seen.now = at(0);
        seen.live.insert(profile().home, live);
        seen.recent.insert(profile().home, recent);
        seen
    }

    #[test]
    fn sessions_of_one_folder_are_told_apart_by_their_titles() {
        let shop = "/Users/x/work/shop";
        let seen = seen(
            vec![session("a", shop, 100, None), session("b", shop, 200, None)],
            vec![
                talk("a", "Fix the cart total", shop, 30),
                talk("b", "Write the invoice mail", shop, 90),
            ],
        );
        let rows = of(&seen, &profile(), Path::new(HOME));
        let titles: Vec<_> = rows.iter().map(|row| row.title.as_str()).collect();
        assert_eq!(titles, ["Fix the cart total", "Write the invoice mail"]);
        assert!(
            rows.iter()
                .all(|row| row.folder == "~/work/shop" && row.running)
        );
    }

    #[test]
    fn running_sessions_come_first_and_a_running_one_is_not_listed_twice() {
        let seen = seen(
            vec![session("old", "/Users/x/a", 7200, None)],
            vec![
                talk("new", "Newest, closed", "/Users/x/b", 10),
                talk("old", "Oldest, running", "/Users/x/a", 4 * 3600),
            ],
        );
        let rows = of(&seen, &profile(), Path::new(HOME));
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (rows[0].running, rows[0].title.as_str()),
            (true, "Oldest, running")
        );
        assert_eq!(rows[0].age, "4\u{a0}h");
        assert_eq!((rows[1].running, rows[1].age.as_str()), (false, "now"));
        assert_eq!(rows[1].app, "—");
    }

    #[test]
    fn the_session_envai_was_started_from_is_the_current_one() {
        let mut seen = seen(
            vec![
                session("me", "/Users/x/a", 60, None),
                session("you", "/Users/x/a", 60, None),
            ],
            vec![talk("gone", "Closed one", "/Users/x/a", 500)],
        );
        seen.this_session = Some("me".into());
        let rows = of(&seen, &profile(), Path::new(HOME));
        let current: Vec<_> = rows.iter().map(|row| row.current).collect();
        assert_eq!(current.iter().filter(|c| **c).count(), 1);
        assert!(
            rows.iter()
                .find(|row| row.current)
                .is_some_and(|row| row.running)
        );
        seen.this_session = Some("gone".into());
        let rows = of(&seen, &profile(), Path::new(HOME));
        assert!(rows.iter().any(|row| row.current && !row.running));
        seen.this_session = None;
        assert!(
            of(&seen, &profile(), Path::new(HOME))
                .iter()
                .all(|row| !row.current)
        );
    }

    #[test]
    fn an_agent_without_ids_or_titles_still_lists_what_runs() {
        let mut seen = seen(
            vec![session("", "/Users/x/a", 90, Some("VS Code"))],
            Vec::new(),
        );
        seen.this_session = Some(String::new());
        let rows = of(&seen, &profile(), Path::new(HOME));
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].title.as_str(), rows[0].app), (UNTITLED, "VS Code"));
        assert!(!rows[0].current, "an empty id is no session");
        assert_eq!(rows[0].age, "1\u{a0}min");
    }

    fn of_antigravity(live: Vec<Session>, recent: Vec<Talk>) -> Vec<(String, bool)> {
        let agent = AgentKind::Antigravity;
        let profile = Profile { agent, ..profile() };
        let rows = of(&seen(live, recent), &profile, Path::new(HOME));
        let told = |row: SessionRow| (row.title, row.running);
        rows.into_iter().map(told).collect()
    }

    #[test]
    fn a_session_without_an_id_is_named_by_the_newest_talk_of_its_folder() {
        let (a, b) = ("/Users/x/a", "/Users/x/b");
        let at_work = |folder, secs| session("", folder, secs, None);
        let talks = || {
            vec![
                talk("1", "The older", a, 50),
                talk("2", "The newest", a, 40),
                talk("3", "Of another folder", b, 10),
            ]
        };
        let named = |title: &str| (title.to_owned(), true);
        assert_eq!(
            of_antigravity(vec![at_work(a, 100)], talks()),
            [named("The newest")],
            "and the closed ones are not listed"
        );
        assert_eq!(
            of_antigravity(vec![at_work(a, 40)], talks()),
            [named("The newest")],
            "written to as it began"
        );
        assert_eq!(
            of_antigravity(vec![at_work(a, 30)], talks()),
            [named(UNTITLED)],
            "all of before it began"
        );
        assert_eq!(
            of_antigravity(vec![at_work(a, 100), at_work(a, 90)], talks()),
            [named(UNTITLED), named(UNTITLED)],
            "nothing says which is whose"
        );
        assert_eq!(
            of_antigravity(vec![at_work(a, 100), at_work(b, 90)], talks()),
            [named("Of another folder"), named("The newest")]
        );
        assert_eq!(of_antigravity(Vec::new(), talks()), []);
    }

    #[test]
    fn a_profile_with_nothing_has_no_rows_and_the_list_is_cut_at_most() {
        assert!(of(&Seen::new(), &profile(), Path::new(HOME)).is_empty());
        let talks = (0..10)
            .map(|n| talk(&format!("t{n}"), "x", "/Users/x/a", 10 + n))
            .collect();
        let rows = of(&seen(Vec::new(), talks), &profile(), Path::new(HOME));
        assert_eq!(rows.len(), MOST);
    }

    #[test]
    fn the_sessions_of_all_profiles_are_one_list_by_when_each_last_wrote() {
        let named = |name: &str| Profile {
            name: name.into(),
            home: format!("/Users/x/.{name}").into(),
            ..profile()
        };
        let profiles = [named("one"), named("none"), named("two")];
        let mut seen = Seen::new();
        seen.now = at(0);
        let folder = "/Users/x/a";
        seen.live.insert(
            profiles[0].home.clone(),
            vec![session("quiet", folder, 900, None)],
        );
        let of_one = vec![
            talk("b", "second", folder, 20),
            talk("quiet", "running", folder, 60),
            talk("d", "alike in one", folder, 80),
        ];
        let of_two = vec![
            talk("a", "first", folder, 10),
            talk("c", "third", folder, 30),
            talk("e", "alike in two", folder, 80),
        ];
        seen.recent.insert(profiles[0].home.clone(), of_one);
        seen.recent.insert(profiles[2].home.clone(), of_two);
        let listed = |most| {
            let rows = of_all(&seen, &profiles, Path::new(HOME), most).into_iter();
            rows.map(|(n, row)| (n, row.title)).collect::<Vec<_>>()
        };
        let all = [
            (2, "first"),
            (0, "second"),
            (2, "third"),
            (0, "running"),
            (0, "alike in one"),
            (2, "alike in two"),
        ];
        let all = all.map(|(n, title)| (n, title.to_owned()));
        assert_eq!(listed(6), all, "one that runs has no place of its own");
        assert_eq!(listed(2), all[..2]);
        assert_eq!(listed(0), []);
        // Each of them is the row its own profile has.
        let rows = of_all(&seen, &profiles, Path::new(HOME), 6);
        for (n, row) in &rows {
            assert!(of(&seen, &profiles[*n], Path::new(HOME)).contains(row));
        }
    }

    #[test]
    fn no_sessions_at_all_are_said_only_once_every_profile_was_looked_at() {
        let mut other = profile();
        other.home = PathBuf::from("/Users/x/.other");
        let mut unlisted = profile();
        unlisted.agent = AgentKind::Antigravity;
        unlisted.home = PathBuf::from("/Users/x/.unlisted");
        let profiles = [profile(), other, unlisted];
        let mut seen = seen(Vec::new(), Vec::new());
        assert_eq!(why_none_of_all(&seen, &profiles), LOOKING);
        assert_eq!(why_none(&seen, &profiles[0]), NO_SESSIONS);
        assert_eq!(why_none(&seen, &profiles[1]), LOOKING);
        seen.recent.insert(profiles[1].home.clone(), Vec::new());
        assert_eq!(why_none_of_all(&seen, &profiles), NO_SESSIONS_AT_ALL);
        assert_eq!(why_none_of_all(&seen, &[]), NO_SESSIONS_AT_ALL);
    }
}
