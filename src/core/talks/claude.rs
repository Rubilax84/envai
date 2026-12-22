//! Recent conversations of one Claude profile, each file read again only
//! once it was written to.
use std::cmp::Reverse;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::{LOOKED_AT, Reader, Talk, Told, files, told};
use crate::core::sessions::Session;
use crate::core::usage_memo::Stamp;

/// What the files looked at last time told, by their paths.
#[derive(Default)]
pub(crate) struct History {
    known: HashMap<PathBuf, (Stamp, Option<Told>)>,
}

impl Reader for History {
    /// The newest a person had, and those running whatever their age.
    fn recent(&mut self, home: &Path, most: usize, running: &[Session]) -> Vec<Talk> {
        self.scan(home, most, running, told)
    }
}

impl History {
    fn scan(
        &mut self,
        home: &Path,
        most: usize,
        running: &[Session],
        read: impl Fn(&Path) -> Option<Told>,
    ) -> Vec<Talk> {
        let mut files: Vec<_> = files(home).collect();
        files.sort_by_key(|(path, when)| (Reverse(*when), path.clone()));
        let mut kept = HashMap::new();
        let mut talks = Vec::new();
        let mut persons = 0;
        for (n, (path, when)) in files.into_iter().enumerate() {
            let id = path.file_stem().and_then(|stem| stem.to_str());
            let runs = running
                .iter()
                .any(|session| Some(session.id.as_str()) == id);
            let newest = n < most * LOOKED_AT && persons < most;
            if !runs && !newest {
                continue;
            }
            let Some(stamp) = Stamp::of(&path) else {
                continue;
            };
            let known = self.known.remove(&path).filter(|(was, _)| *was == stamp);
            let (stamp, told) = known.unwrap_or_else(|| (stamp, read(&path)));
            if let Some(told) = &told {
                let listed = newest && told.is_a_persons;
                persons += usize::from(listed);
                if listed || runs {
                    talks.push(told.at(when));
                }
            }
            kept.insert(path, (stamp, told));
        }
        self.known = kept;
        talks
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::time::{Duration, SystemTime};

    use super::*;

    fn at(secs: u64) -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000 + secs)
    }

    fn write(home: &Path, id: &str, said: &str, when: u64) -> PathBuf {
        let project = home.join("projects/-garden");
        fs::create_dir_all(&project).unwrap();
        let path = project.join(format!("{id}.jsonl"));
        let line =
            serde_json::json!({"type": "user", "cwd": "/garden", "message": {"content": said}});
        fs::write(&path, format!("{line}\n")).unwrap();
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(at(when)).unwrap();
        path
    }

    fn running(id: &str) -> Session {
        Session {
            id: id.into(),
            folder: "/garden".into(),
            since: 0,
            status: None,
            from: None,
            version: None,
            restarts_into: None,
        }
    }

    /// The titles, and which files were read for them.
    fn look(
        history: &mut History,
        home: &Path,
        most: usize,
        runs: &[Session],
    ) -> (Vec<String>, Vec<String>) {
        let read = RefCell::new(Vec::new());
        let talks = history.scan(home, most, runs, |path| {
            let name = path.file_stem().unwrap().to_str().unwrap();
            read.borrow_mut().push(name.to_owned());
            told(path)
        });
        let titles = talks.into_iter().map(|talk| talk.title).collect();
        (titles, read.into_inner())
    }

    #[test]
    fn a_file_is_read_again_only_when_its_time_or_its_size_changed() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        write(home, "a", "Plant ferns", 1);
        write(home, "b", "Water moss", 2);
        let mut history = History::default();
        let look = |history: &mut History| look(history, home, 6, &[]);
        assert_eq!(look(&mut history).1, ["b", "a"]);
        assert_eq!(
            look(&mut history),
            (vec!["Water moss".into(), "Plant ferns".into()], vec![])
        );
        write(home, "a", "Plant roses", 1);
        assert!(look(&mut history).1.is_empty(), "same time, same size");
        write(home, "a", "Plant irises", 1);
        assert_eq!(look(&mut history).1, ["a"], "another size");
        write(home, "a", "Plant tulips", 3);
        assert_eq!(
            look(&mut history).0,
            ["Plant tulips", "Water moss"],
            "another time"
        );
        fs::remove_file(home.join("projects/-garden/b.jsonl")).unwrap();
        look(&mut history);
        assert_eq!(history.known.len(), 1, "one that is gone is forgotten");
    }

    #[test]
    fn a_file_with_nothing_to_tell_is_remembered_too() {
        let tmp = tempfile::tempdir().unwrap();
        write(tmp.path(), "a", "<system-reminder>x</system-reminder>", 1);
        let mut history = History::default();
        assert_eq!(
            look(&mut history, tmp.path(), 6, &[]),
            (vec![], vec!["a".into()])
        );
        assert_eq!(look(&mut history, tmp.path(), 6, &[]), (vec![], vec![]));
    }

    #[test]
    fn one_that_runs_is_found_past_the_newest_and_takes_no_place_of_theirs() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        for (n, said) in ["Oldest", "Older", "Newer", "Newest"].iter().enumerate() {
            write(home, &format!("t{n}"), said, n as u64);
        }
        let of = |runs: &[Session]| look(&mut History::default(), home, 2, runs);
        assert_eq!(of(&[]).0, ["Newest", "Newer"]);
        let (titles, read) = of(&[running("t0")]);
        assert_eq!(titles, ["Newest", "Newer", "Oldest"]);
        assert_eq!(read, ["t3", "t2", "t0"], "and what is between stays closed");
        assert_eq!(of(&[running("t3")]).0, ["Newest", "Newer"], "listed once");
        assert_eq!(of(&[running("")]).0, ["Newest", "Newer"]);
    }

    #[test]
    fn a_program_s_conversation_is_listed_only_while_it_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let path = write(tmp.path(), "a", "x", 1);
        let line = r#"{"type":"user","entrypoint":"sdk-cli","cwd":"/garden","message":{"content":"Check it"}}"#;
        fs::write(&path, line).unwrap();
        let of = |runs: &[Session]| look(&mut History::default(), tmp.path(), 2, runs).0;
        assert!(of(&[]).is_empty());
        assert_eq!(of(&[running("a")]), ["Check it"]);
    }
}
