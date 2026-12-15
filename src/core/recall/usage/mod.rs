//! `envai recall --stats`: how often the sessions of each Claude profile in
//! scope looked something up through recall and handoff in a window, so
//! whether agents use it can be watched without a script. Counts only:
//! nothing a session said is kept or printed. Only transcripts written in
//! the window are opened.

mod call;
mod read;

use std::path::PathBuf;

pub use call::{Call, call_of};
pub use read::calls_in;

use super::scope::TranscriptRef;
use super::since::Since;

/// One profile's lookups in the window, and the transcripts they were in.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Usage {
    pub search: usize,
    pub show: usize,
    pub commit: usize,
    pub handoff: usize,
    /// Main sessions written in the window, and those that made a lookup.
    pub sessions: usize,
    pub sessions_calling: usize,
    /// Subagent transcripts written in the window, and those that made one.
    pub subagents: usize,
    pub subagents_calling: usize,
}

impl Usage {
    /// Every lookup, of any kind.
    pub fn calls(&self) -> usize {
        self.search + self.show + self.commit + self.handoff
    }

    fn add(&mut self, subagent: bool, calls: &[Call]) {
        let (seen, calling) = match subagent {
            true => (&mut self.subagents, &mut self.subagents_calling),
            false => (&mut self.sessions, &mut self.sessions_calling),
        };
        *seen += 1;
        *calling += usize::from(!calls.is_empty());
        for call in calls {
            *match call {
                Call::Search => &mut self.search,
                Call::Show => &mut self.show,
                Call::Commit => &mut self.commit,
                Call::Handoff => &mut self.handoff,
            } += 1;
        }
    }
}

/// Each of `profiles`, in that order, with the lookups of its
/// `transcripts` written since `since`; one that cannot be read is left out.
pub fn tally(
    profiles: &[PathBuf],
    transcripts: &[TranscriptRef],
    since: &Since,
) -> Vec<(PathBuf, Usage)> {
    let mut tallied: Vec<(PathBuf, Usage)> = profiles
        .iter()
        .map(|profile| (profile.clone(), Usage::default()))
        .collect();
    for transcript in transcripts.iter().filter(|t| since.may_hold(t)) {
        let Some((_, usage)) = tallied.iter_mut().find(|(p, _)| *p == transcript.profile) else {
            continue;
        };
        if let Ok(calls) = calls_in(&transcript.path, since) {
            usage.add(transcript.address.agent.is_some(), &calls);
        }
    }
    tallied
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    use serde_json::json;

    use super::*;
    use crate::core::recall::{Address, Format};
    use crate::core::utc;

    fn transcript(
        dir: &Path,
        profile: &str,
        name: &str,
        agent: bool,
        commands: &[&str],
    ) -> TranscriptRef {
        let path = dir.join(name);
        let now = utc::written(SystemTime::now());
        let lines: Vec<String> = commands
            .iter()
            .map(|command| {
                json!({"type": "assistant", "timestamp": now, "message": {"content": [
                    {"type": "tool_use", "id": "t", "name": "Bash", "input": {"command": command}}
                ]}})
                .to_string()
            })
            .collect();
        std::fs::write(&path, lines.join("\n")).unwrap();
        TranscriptRef {
            path,
            profile: PathBuf::from(profile),
            modified: SystemTime::now(),
            address: Address {
                session: name.into(),
                agent: agent.then(|| "a1".into()),
            },
            format: Format::Claude,
        }
    }

    fn week() -> Since {
        Since::parse("7d", SystemTime::now()).unwrap()
    }

    #[test]
    fn a_profile_with_no_transcripts_is_listed_with_nothing() {
        let tallied = tally(&[PathBuf::from("/p/main")], &[], &week());
        assert_eq!(tallied, [(PathBuf::from("/p/main"), Usage::default())]);
    }

    #[test]
    fn sessions_and_subagents_are_counted_apart_and_by_kind_per_profile() {
        let dir = tempfile::tempdir().unwrap();
        let found = [
            transcript(
                dir.path(),
                "/p/main",
                "s1",
                false,
                &["envai recall x", "envai recall --show s#1"],
            ),
            transcript(dir.path(), "/p/main", "s2", false, &["git log"]),
            transcript(
                dir.path(),
                "/p/main",
                "s3",
                true,
                &["envai recall --commit 1a2b3c4", "envai handoff"],
            ),
            transcript(dir.path(), "/p/work", "s4", false, &["envai recall y"]),
        ];
        let profiles = [PathBuf::from("/p/main"), PathBuf::from("/p/work")];
        let tallied = tally(&profiles, &found, &week());
        let main = Usage {
            search: 1,
            show: 1,
            commit: 1,
            handoff: 1,
            sessions: 2,
            sessions_calling: 1,
            subagents: 1,
            subagents_calling: 1,
        };
        let work = Usage {
            search: 1,
            sessions: 1,
            sessions_calling: 1,
            ..Usage::default()
        };
        assert_eq!(
            tallied,
            [(profiles[0].clone(), main), (profiles[1].clone(), work)]
        );
        assert_eq!(tallied[0].1.calls(), 4);
    }

    #[test]
    fn a_transcript_last_written_before_the_window_is_not_opened() {
        let dir = tempfile::tempdir().unwrap();
        let mut old = transcript(dir.path(), "/p/main", "s1", false, &["envai recall x"]);
        old.modified = SystemTime::now() - Duration::from_secs(30 * 86_400);
        let tallied = tally(&[PathBuf::from("/p/main")], &[old], &week());
        assert_eq!(tallied[0].1, Usage::default());
    }

    #[test]
    fn an_unreadable_transcript_or_one_of_a_profile_not_listed_is_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let mut gone = transcript(dir.path(), "/p/main", "s1", false, &["envai recall x"]);
        gone.path = dir.path().join("gone.jsonl");
        let stranger = transcript(dir.path(), "/p/other", "s2", false, &["envai recall x"]);
        let tallied = tally(&[PathBuf::from("/p/main")], &[gone, stranger], &week());
        assert_eq!(tallied, [(PathBuf::from("/p/main"), Usage::default())]);
    }
}
