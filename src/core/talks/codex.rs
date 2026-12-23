//! Recent conversations from one Codex home.
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use super::{Reader, Talk, UNTITLED, clean, is_an_id};
use crate::core::recall::mask::mask;
use crate::core::recall::{codex_rollout, codex_scope};
use crate::core::sessions::Session;

const INDEX: u64 = 1024 * 1024;
const HEAD: u64 = 256 * 1024;

/// The unchanging part of each rollout in one profile.
#[derive(Default)]
pub(crate) struct History {
    known: HashMap<PathBuf, Head>,
}

enum Head {
    Excluded,
    Conversation {
        id: String,
        folder: PathBuf,
        prompt: Option<String>,
    },
}

impl Reader for History {
    /// One that runs was written lately, so it is among the newest.
    fn recent(&mut self, home: &Path, most: usize, _: &[Session]) -> Vec<Talk> {
        self.scan(home, most, read)
    }
}

impl History {
    fn scan(
        &mut self,
        home: &Path,
        most: usize,
        read: impl Fn(&Path, &Path) -> Option<Head>,
    ) -> Vec<Talk> {
        let files = codex_scope::rollouts(home).unwrap_or_default();
        let names = index(home).unwrap_or_default();
        let mut seen = HashSet::new();
        let mut kept = HashMap::new();
        let talks = files
            .into_iter()
            .filter_map(|path| {
                let when = path.symlink_metadata().ok()?.modified().ok()?;
                let head = self.known.remove(&path).or_else(|| read(home, &path))?;
                let (id, folder, prompt) = match &head {
                    Head::Excluded => {
                        kept.insert(path, head);
                        return None;
                    }
                    Head::Conversation { id, folder, prompt } => (id, folder, prompt),
                };
                let title = names
                    .get(id)
                    .filter(|s| !s.trim().is_empty())
                    .map(|s| clean(s))
                    .or_else(|| prompt.clone())
                    .unwrap_or_else(|| UNTITLED.into());
                let talk = Talk {
                    id: id.clone(),
                    folder: folder.clone(),
                    title,
                    when,
                };
                if prompt.is_some() {
                    kept.insert(path, head);
                }
                seen.insert(talk.id.clone()).then_some(talk)
            })
            .take(most)
            .collect();
        self.known = kept;
        talks
    }
}

fn read(home: &Path, path: &Path) -> Option<Head> {
    let file = codex_scope::open_in(home, path)?;
    let mut lines = BufReader::new(file.take(HEAD)).split(b'\n');
    let meta = codex_rollout::metadata(&lines.next()?.ok()?)?;
    if meta.is_an_exec() || meta.is_a_subagent() {
        return Some(Head::Excluded);
    }
    let id = meta.id.filter(|id| is_an_id(id))?;
    let folder = meta.cwd.filter(|p| p.is_absolute()).unwrap_or_default();
    let prompt = lines
        .map_while(Result::ok)
        .find_map(|line| codex_rollout::prompt(&serde_json::from_slice(&line).ok()?))
        .map(|said| clean(&mask(&said)));
    Some(Head::Conversation { id, folder, prompt })
}

/// Later entries rename the same thread. An entry cut by the bound is no JSON
/// and falls out by itself.
fn index(home: &Path) -> Option<HashMap<String, String>> {
    let mut file = codex_scope::open_in(home, &home.join("session_index.jsonl"))?;
    let offset = file.metadata().ok()?.len().saturating_sub(INDEX);
    file.seek(SeekFrom::Start(offset)).ok()?;
    let mut bytes = Vec::new();
    file.take(INDEX).read_to_end(&mut bytes).ok()?;
    Some(
        bytes
            .split(|b| *b == b'\n')
            .filter_map(|line| {
                let entry: Value = serde_json::from_slice(line).ok()?;
                Some((
                    entry["id"].as_str()?.into(),
                    entry["thread_name"].as_str()?.into(),
                ))
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;
    use std::os::unix::fs::symlink;

    fn rollout(home: &Path, id: &str, source: &str, prompt: &str) -> PathBuf {
        let day = home.join("sessions/2026/02/03");
        fs::create_dir_all(&day).unwrap();
        let path = day.join(format!("rollout-{id}.jsonl"));
        let meta =
            json!({"type":"session_meta","payload":{"id":id,"source":source,"cwd":"/work/fern"}});
        let event = json!({"type":"event_msg","payload":{"type":"user_message","message":prompt}});
        fs::write(&path, format!("{meta}\n{event}\n")).unwrap();
        path
    }

    #[test]
    fn newer_exec_rollouts_do_not_consume_the_history_limit() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let older = rollout(home, "older", "cli", "First");
        fs::File::open(older)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();
        for i in 0..100 {
            rollout(home, &format!("job-{i}"), "exec", "");
        }
        let mut history = History::default();
        let found = history.recent(home, 1, &[]);
        assert_eq!(found[0].title, "First");
        assert_eq!(history.known.len(), 101);
    }

    #[test]
    fn known_rollouts_stay_closed_while_names_and_times_refresh() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let path = rollout(home, "fern", "cli", "Original");
        let job = rollout(home, "job", "exec", "");
        let mut history = History::default();
        assert_eq!(history.recent(home, 50, &[])[0].title, "Original");
        fs::write(
            home.join("session_index.jsonl"),
            r#"{"id":"fern","thread_name":"Renamed"}"#,
        )
        .unwrap();
        fs::File::open(&path)
            .unwrap()
            .set_modified(std::time::UNIX_EPOCH)
            .unwrap();
        let found = history.scan(home, 50, |_, _| panic!("reopened rollout"));
        assert_eq!(found[0].title, "Renamed");
        assert_eq!(found[0].when, std::time::UNIX_EPOCH);
        fs::remove_file(job).unwrap();
        fs::remove_file(home.join("session_index.jsonl")).unwrap();
        assert_eq!(history.recent(home, 50, &[])[0].title, "Original");
        assert_eq!(history.known.len(), 1);
        rollout(home, "new", "cli", "New");
        assert_eq!(history.recent(home, 1, &[])[0].title, "New");
        assert!(!history.known.contains_key(&path));
    }

    #[test]
    fn one_with_no_message_is_untitled_until_the_first() {
        use std::io::Write;
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let path = rollout(home, "green", "cli", "");
        let mut history = History::default();
        assert_eq!(history.recent(home, 50, &[])[0].title, UNTITLED);
        let event = json!({"type":"event_msg","payload":{"type":"user_message","message":"Later"}});
        let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
        writeln!(file, "{event}").unwrap();
        assert_eq!(history.recent(home, 50, &[])[0].title, "Later");
    }

    #[test]
    fn a_secret_in_the_first_prompt_is_masked_before_the_prompt_is_cut() {
        let tmp = tempfile::tempdir().unwrap();
        let secret = format!("ghp_{}", "a1B2".repeat(9));
        let said = format!("{} {secret}", "x".repeat(105));
        rollout(tmp.path(), "fern", "cli", &said);
        let title = &History::default().recent(tmp.path(), 1, &[])[0].title;
        assert_eq!(*title, format!("{} [masked]", "x".repeat(105)));
    }

    #[test]
    fn codex_names_are_local_and_prompts_skip_injected_text() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        assert!(History::default().recent(home, 50, &[]).is_empty());
        let day = home.join("sessions/2026/01/02");
        fs::create_dir_all(&day).unwrap();
        let message = |text: &str| {
            json!({"type":"response_item","payload":{"type":"message","role":"user","content":[{"text":text}]}}).to_string()
        };
        let messages = [
            "# AGENTS.md instructions here",
            "<environment_context>skip</environment_context>",
            "First\n question\u{1b}",
            "later",
        ]
        .map(message)
        .join("\n");
        for (i, (id, source)) in [
            ("one", json!("cli")),
            ("two", json!("vscode")),
            ("three", json!("exec")),
            ("four", json!({"subagent":{}})),
            ("--help", Value::Null),
            ("", Value::Null),
            ("one", Value::Null),
        ]
        .into_iter()
        .enumerate()
        {
            let meta = json!({"type":"session_meta","payload":{"id":id,"source":source,"cwd":"/work/fern"}});
            fs::write(
                day.join(format!("rollout-{i}.jsonl")),
                format!("{meta}\n{messages}"),
            )
            .unwrap();
        }
        let index = home.join("session_index.jsonl");
        let outside = home.join("elsewhere");
        fs::write(&outside, "{\"id\":\"one\",\"thread_name\":\"wrong\"}").unwrap();
        symlink(&outside, &index).unwrap();
        symlink(&outside, day.join("rollout-link.jsonl")).unwrap();
        let found = History::default().recent(home, 50, &[]);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|t| t.title == "First question�"));
        fs::remove_file(&index).unwrap();
        fs::write(
            index,
            r#"{"id":"one","thread_name":"old"}
{"id":"one","thread_name":"Final\n name\u001b"}
broken"#,
        )
        .unwrap();
        let named = History::default().recent(home, 50, &[]);
        assert_eq!(
            named.iter().find(|t| t.id == "one").unwrap().title,
            "Final name�"
        );
        assert_eq!(
            named.iter().find(|t| t.id == "two").unwrap().title,
            "First question�"
        );
    }

    #[test]
    fn a_session_codex_exec_began_is_left_out_whatever_its_source_says() {
        let tmp = tempfile::tempdir().unwrap();
        let day = tmp.path().join("sessions/2026/01/02");
        fs::create_dir_all(&day).unwrap();
        for (id, originator) in [("judged", "codex_exec"), ("typed", "codex-tui")] {
            let meta = json!({"type":"session_meta","payload":{"id":id,"source":"vscode","originator":originator}});
            fs::write(day.join(format!("rollout-{id}.jsonl")), meta.to_string()).unwrap();
        }
        let found = History::default().recent(tmp.path(), 50, &[]);
        assert_eq!(found.iter().map(|t| &t.id).collect::<Vec<_>>(), ["typed"]);
    }

    #[test]
    fn only_the_end_of_a_long_index_is_read() {
        let tmp = tempfile::tempdir().unwrap();
        let entry = |id: &str| format!("{{\"id\":\"{id}\",\"thread_name\":\"Fern\"}}\n");
        let long = " ".repeat(INDEX as usize) + "\n";
        let text = entry("early") + &long + &entry("late");
        fs::write(tmp.path().join("session_index.jsonl"), text).unwrap();
        let names = index(tmp.path()).unwrap();
        assert_eq!(names.keys().collect::<Vec<_>>(), ["late"]);
    }

    #[test]
    fn codex_reads_only_the_head_and_keeps_one_of_no_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let day = home.join("sessions/2026/02/01");
        fs::create_dir_all(&day).unwrap();
        let meta =
            json!({"type":"session_meta","payload":{"id":"abcdefghijkl","cwd":"/work/fern"}});
        let event =
            json!({"type":"event_msg","payload":{"type":"user_message","message":"x".repeat(150)}});
        fs::write(
            day.join("rollout-a.jsonl"),
            format!("{meta}\n{}\n{event}", " ".repeat(HEAD as usize)),
        )
        .unwrap();
        let meta = json!({"type":"session_meta","payload":{"id":"second"}});
        fs::write(day.join("rollout-b.jsonl"), format!("{meta}\n{event}")).unwrap();
        let found = History::default().recent(home, 50, &[]);
        assert_eq!(found.len(), 2);
        assert!(
            found
                .iter()
                .any(|t| t.id == "abcdefghijkl" && t.title == UNTITLED)
        );
        assert!(
            found
                .iter()
                .any(|t| t.folder.as_os_str().is_empty() && t.title == "x".repeat(120))
        );
    }
}
