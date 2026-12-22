//! The rows of a profile's table of sessions: the ones at work, then the
//! newest it had. Built from what the loop already holds, so drawing reads
//! no file and runs no process.

use std::path::Path;
use std::time::{Duration, SystemTime};

use super::Seen;
use crate::core::fsutil::tilde;
use crate::core::profile::Profile;
use crate::core::sessions::Session;
use crate::core::talks::Talk;
use crate::ui::ago;
use crate::ui::listing;

/// A session that started before its conversation was written down, or one
/// of an agent that keeps no titles.
pub(super) const UNTITLED: &str = "untitled";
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
pub(super) fn are_looked_for(seen: &Seen, profile: &Profile) -> bool {
    crate::core::talks::has_history(profile.agent) && !seen.recent.contains_key(&profile.home)
}

/// The running first, each group newest first.
pub(super) fn of(seen: &Seen, profile: &Profile, home: &Path) -> Vec<SessionRow> {
    let talks = seen
        .recent
        .get(&profile.home)
        .map_or(&[][..], Vec::as_slice);
    let is_current = |id: &str| !id.is_empty() && seen.this_session.as_deref() == Some(id);
    let mut running: Vec<(SystemTime, SessionRow)> = seen
        .running(&profile.home)
        .iter()
        .map(|session| {
            let talk = talk_of(session, talks);
            let at = talk.map_or_else(|| started(session), |talk| talk.when);
            let row = SessionRow {
                running: true,
                age: ago::short(at, seen.now),
                title: match talk {
                    Some(talk) => talk.title.clone(),
                    None if profile.agent == crate::core::agent::AgentKind::Codex => {
                        crate::core::talks::label(&session.folder, &session.id)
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
    let at_work = |talk: &&Talk| !seen.running(&profile.home).iter().any(|s| talk_is(s, talk));
    let stopped = talks.iter().filter(at_work).map(|talk| SessionRow {
        running: false,
        age: ago::short(talk.when, seen.now),
        title: talk.title.clone(),
        folder: tilde(&talk.folder, home),
        app: UNKNOWN_APP,
        current: is_current(&talk.id),
    });
    let rows = running.into_iter().map(|(_, row)| row).chain(stopped);
    rows.take(MOST).collect()
}

fn talk_is(session: &Session, talk: &Talk) -> bool {
    !session.id.is_empty() && session.id == talk.id
}

fn talk_of<'a>(session: &Session, talks: &'a [Talk]) -> Option<&'a Talk> {
    talks.iter().find(|talk| talk_is(session, talk))
}

fn started(session: &Session) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(session.since)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::core::agent::AgentKind;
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

    #[test]
    fn a_profile_with_nothing_has_no_rows_and_the_list_is_cut_at_most() {
        assert!(of(&Seen::new(), &profile(), Path::new(HOME)).is_empty());
        let talks = (0..10)
            .map(|n| talk(&format!("t{n}"), "x", "/Users/x/a", 10 + n))
            .collect();
        let rows = of(&seen(Vec::new(), talks), &profile(), Path::new(HOME));
        assert_eq!(rows.len(), MOST);
    }
}
