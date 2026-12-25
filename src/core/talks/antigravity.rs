//! What the Antigravity windows at work talk of. Antigravity tells no window's
//! conversation and names none, so what is found is each conversation written
//! since the oldest window began, with the folder it runs in and the first
//! request of the person. With no window at work nothing is read.
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::{Reader, Talk, clean, first_words};
use crate::core::plain_file;
use crate::core::recall::{antigravity_brain, antigravity_scope};
use crate::core::sessions::Session;
use crate::core::usage_memo::Stamp;

const HEAD: u64 = 256 * 1024;

#[derive(Default)]
pub(crate) struct History {
    known: HashMap<PathBuf, (Stamp, Found)>,
}

/// Neither changes once it is there.
#[derive(Clone, Default)]
struct Found {
    title: Option<String>,
    folder: Option<PathBuf>,
}

impl Found {
    fn is_whole(&self) -> bool {
        self.title.is_some() && self.folder.is_some()
    }
}

impl Reader for History {
    fn recent(&mut self, home: &Path, most: usize, running: &[Session]) -> Vec<Talk> {
        self.scan(home, most, running, read)
    }
}

impl History {
    fn scan(
        &mut self,
        home: &Path,
        most: usize,
        running: &[Session],
        read: impl Fn(&Path) -> Found,
    ) -> Vec<Talk> {
        let Some(since) = running.iter().map(|session| session.since).min() else {
            return Vec::new();
        };
        let since = SystemTime::UNIX_EPOCH + Duration::from_millis(since);
        let mut stamps: Vec<_> = antigravity_scope::transcript_files(home)
            .iter()
            .filter_map(|path| Stamp::of(path))
            .filter(|stamp| stamp.modified >= since)
            .collect();
        stamps.sort_by_key(|stamp| std::cmp::Reverse(stamp.modified));
        let mut kept = HashMap::new();
        let mut talks = Vec::new();
        for stamp in stamps.into_iter().take(most) {
            let known = self.known.remove(&stamp.path);
            let known = known.filter(|(was, found)| *was == stamp || found.is_whole());
            let found = known.map_or_else(|| read(&stamp.path), |(_, found)| found);
            let id = antigravity_brain::session_id(&stamp.path);
            if let (Some(id), Some(title), Some(folder)) = (id, &found.title, &found.folder) {
                talks.push(Talk {
                    id: id.into(),
                    folder: folder.clone(),
                    title: title.clone(),
                    when: stamp.modified,
                });
            }
            kept.insert(stamp.path.clone(), (stamp, found));
        }
        self.known = kept;
        talks
    }
}

/// The folder is asked for only where there is a title for it: it takes a
/// look into a database.
fn read(path: &Path) -> Found {
    let title = head(path).and_then(|text| {
        let entries = antigravity_brain::entries_from_str(&text);
        first_words(entries).map(|said| clean(&said))
    });
    let folder = title
        .as_ref()
        .and_then(|_| antigravity_brain::session_cwd(path).ok().flatten())
        // As the system names the folder a window works in.
        .map(|folder| folder.canonicalize().unwrap_or(folder));
    Found { title, folder }
}

/// The whole lines of the first part of the file.
fn head(path: &Path) -> Option<String> {
    let mut bytes = Vec::new();
    let file = plain_file::regular(path).ok()?;
    file.take(HEAD).read_to_end(&mut bytes).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::fs;
    use std::fs::File;

    use super::*;

    const NOW: u64 = 1_800_000_000;

    fn id(n: u8) -> String {
        format!("0000000{n}-4e5f-4a6b-8c7d-9e8f7a6b5c4d")
    }

    #[cfg(target_os = "macos")]
    fn request(words: &str) -> String {
        let content = format!("<USER_REQUEST>\n{words}\n</USER_REQUEST>");
        let step = serde_json::json!({
            "step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT",
            "status": "DONE", "created_at": "2026-12-08T10:00:00Z", "content": content
        });
        format!("{step}\n")
    }

    /// A conversation written to so many seconds ago.
    fn write(home: &Path, n: u8, said: &str, secs_ago: u64) -> PathBuf {
        let logs = format!("brain/{}/.system_generated/logs", id(n));
        let logs = home.join(logs);
        fs::create_dir_all(&logs).unwrap();
        let path = logs.join("transcript.jsonl");
        fs::write(&path, said).unwrap();
        let file = File::options().write(true).open(&path).unwrap();
        let when = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW - secs_ago);
        file.set_modified(when).unwrap();
        path
    }

    fn window(secs_ago: u64) -> Session {
        Session {
            id: String::new(),
            folder: "/garden".into(),
            since: (NOW - secs_ago) * 1000,
            status: None,
            from: None,
            version: None,
            restarts_into: None,
        }
    }

    /// The titles, and how many files were read for them.
    fn look(
        history: &mut History,
        home: &Path,
        most: usize,
        running: &[Session],
        folder: Option<&str>,
    ) -> (Vec<String>, usize) {
        let read = RefCell::new(0);
        let talks = history.scan(home, most, running, |path| {
            *read.borrow_mut() += 1;
            let title = head(path).unwrap().lines().next().map(str::to_owned);
            Found {
                title: title.filter(|title| !title.is_empty()),
                folder: folder.map(PathBuf::from),
            }
        });
        let titles = talks.into_iter().map(|talk| talk.title).collect();
        (titles, read.into_inner())
    }

    #[test]
    fn what_was_written_since_the_oldest_window_began_is_found_newest_first() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        for (n, secs_ago) in [(1, 300), (2, 200), (3, 100), (4, 10)] {
            write(home, n, &format!("talk {n}"), secs_ago);
        }
        let of = |most, running: &[Session]| {
            look(
                &mut History::default(),
                home,
                most,
                running,
                Some("/garden"),
            )
        };
        assert_eq!(of(6, &[]), (vec![], 0), "with no window nothing is read");
        let two = [window(50), window(200)];
        assert_eq!(
            of(6, &two),
            (vec!["talk 4".into(), "talk 3".into(), "talk 2".into()], 3)
        );
        assert_eq!(of(1, &two), (vec!["talk 4".into()], 1));
        assert_eq!(of(6, &[window(5)]), (vec![], 0));
    }

    #[test]
    fn what_was_found_is_kept_and_what_was_missing_is_looked_for_after_a_write() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path();
        let running = [window(500)];
        write(home, 1, "", 100);
        let mut history = History::default();
        let mut of = |folder| look(&mut history, home, 6, &running, folder);
        assert_eq!(of(Some("/garden")), (vec![], 1), "nothing said yet");
        assert_eq!(of(Some("/garden")), (vec![], 0), "nor written to since");
        write(home, 1, "Plant ferns", 90);
        assert_eq!(of(None), (vec![], 1), "said, and no folder is told");
        write(home, 1, "Plant ferns", 80);
        assert_eq!(of(Some("/garden")), (vec!["Plant ferns".into()], 1));
        write(home, 1, "Plant ferns\nmore", 70);
        assert_eq!(
            of(None),
            (vec!["Plant ferns".into()], 0),
            "neither changes: a longer file is not read again"
        );
        fs::remove_dir_all(home.join("brain")).unwrap();
        of(None);
        assert!(history.known.is_empty(), "one that is gone is forgotten");
    }

    /// The database as Antigravity writes it, with the system's own program.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_window_s_talk_has_the_first_request_masked_and_the_folder_of_its_database() {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().canonicalize().unwrap();
        let secret = format!("ghp_{}", "a1B2".repeat(9));
        let said = request(&format!("Water the moss\nwith {secret}")) + &request("Later");
        write(&home, 1, &said, 10);
        let mut history = History::default();
        let mut of = || history.recent(&home, 6, &[window(20)]);
        assert_eq!(of(), [], "no folder is told");
        let field = |number: u8, body: &[u8]| {
            let mut out = vec![(number << 3) | 2, u8::try_from(body.len()).unwrap()];
            out.extend_from_slice(body);
            out
        };
        let blob = field(1, &field(2, b"file:///garden"));
        let hex: String = blob.iter().map(|b| format!("{b:02X}")).collect();
        let (id, folder) = (id(1), home.join("conversations"));
        fs::create_dir(&folder).unwrap();
        let made = std::process::Command::new("/usr/bin/sqlite3")
            .arg(folder.join(format!("{id}.db")))
            .arg(format!(
                "create table trajectory_metadata_blob(id text, data blob); \
                 insert into trajectory_metadata_blob values ('{id}', X'{hex}');"
            ))
            .status();
        assert!(made.unwrap().success());
        write(&home, 1, &said, 5);
        let found = of();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].title, "Water the moss with [masked]");
        assert_eq!(found[0].folder, Path::new("/garden"));
        assert_eq!(found[0].id, id);
        assert_eq!(
            found[0].when,
            SystemTime::UNIX_EPOCH + Duration::from_secs(NOW - 5)
        );
    }
}
