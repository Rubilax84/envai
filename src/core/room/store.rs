//! Where a room is kept: a folder only its owner can enter, with the setup in
//! `room.json` and what was said in `log.jsonl`, one entry a line, only ever
//! added to. Several agents' servers write it at once, so every change is
//! made under the kernel's lock on `lock`.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};

use super::entry::{Entry, Kind, Setup, Stance, checked_name};
use crate::core::fsutil::{PRIVATE_FILE, lock_file, private_dir, write_atomic};
use crate::core::recall::mask::mask_discussion;

const SETUP: &str = "room.json";
const LOG: &str = "log.jsonl";
const LOCK: &str = "lock";
const SEATS: &str = "seats";
/// What a room's log may grow to. Far more than twenty rounds of six
/// members at the longest message each.
pub const MOST_LOG: u64 = 4 * 1024 * 1024;

/// The folder the rooms are kept in.
#[derive(Debug, Clone)]
pub struct Rooms {
    dir: PathBuf,
}

impl Rooms {
    pub fn at(dir: PathBuf) -> Self {
        Self { dir }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// A new room. One of the same name is not replaced. What looks like a
    /// secret in the topic is masked, as in what is said later.
    pub fn open_new(&self, name: &str, setup: Setup) -> Result<Room> {
        let mut setup = setup.checked()?;
        setup.topic = mask_discussion(&setup.topic);
        let dir = self.dir.join(checked_name(name)?);
        if dir.exists() {
            bail!("there is a room called {name} already")
        }
        private_dir(&dir)?;
        write_atomic(&dir.join(SETUP), &serde_json::to_vec_pretty(&setup)?)?;
        Ok(Room {
            name: name.into(),
            dir,
            setup,
        })
    }

    pub fn room(&self, name: &str) -> Result<Room> {
        let dir = self.dir.join(checked_name(name)?);
        let file = dir.join(SETUP);
        let bytes = match fs::read(&file) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                bail!("there is no room called {name}: open it with envai room open {name}")
            }
            Err(error) => {
                return Err(error).with_context(|| format!("cannot read {}", file.display()));
            }
        };
        let setup: Setup = serde_json::from_slice(&bytes)
            .with_context(|| format!("{} is not a room's setup", file.display()))?;
        Ok(Room {
            name: name.into(),
            dir,
            setup: setup.checked()?,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Room {
    pub name: String,
    pub dir: PathBuf,
    pub setup: Setup,
}

/// The room held for one change: nobody else reads or writes it meanwhile.
pub struct Held<'a> {
    room: &'a Room,
    _lock: File,
}

/// A member's seat, held for as long as the value lives: a second server
/// cannot speak as the same member.
pub struct Seat {
    _file: File,
}

impl Room {
    /// Everything said so far. A line that is not an entry (one cut short
    /// by a full disk) is passed over.
    pub fn entries(&self) -> Result<Vec<Entry>> {
        read_log(&self.dir.join(LOG))
    }

    /// How far the log has grown: it changes whenever something is said.
    pub fn mark(&self) -> u64 {
        fs::metadata(self.dir.join(LOG)).map_or(0, |found| found.len())
    }

    pub fn hold(&self) -> Result<Held<'_>> {
        let path = self.dir.join(LOCK);
        let file = lock_file(&path).with_context(|| format!("cannot open {}", path.display()))?;
        file.lock()
            .with_context(|| format!("cannot lock {}", path.display()))?;
        Ok(Held {
            room: self,
            _lock: file,
        })
    }

    /// Takes the seat of the member `name`, without waiting.
    pub fn take_seat(&self, name: &str) -> Result<Seat> {
        let dir = self.dir.join(SEATS);
        private_dir(&dir)?;
        let path = dir.join(checked_name(name)?);
        let file = lock_file(&path).with_context(|| format!("cannot open {}", path.display()))?;
        match file.try_lock() {
            Ok(()) => Ok(Seat { _file: file }),
            Err(TryLockError::WouldBlock) => {
                bail!("{name} is in the room already, from another connection")
            }
            Err(TryLockError::Error(error)) => {
                Err(error).with_context(|| format!("cannot lock {}", path.display()))
            }
        }
    }
}

impl Held<'_> {
    pub fn entries(&self) -> Result<Vec<Entry>> {
        self.room.entries()
    }

    /// Adds what `from` said after `entries` (what [`Held::entries`] read).
    pub fn add(
        &self,
        entries: &[Entry],
        from: &str,
        kind: Kind,
        stance: Option<Stance>,
        text: &str,
    ) -> Result<Entry> {
        let path = self.room.dir.join(LOG);
        let entry = Entry {
            id: entries.last().map_or(1, |last| last.id + 1),
            at: now(),
            from: from.into(),
            kind,
            stance,
            text: text.into(),
        };
        let mut line = serde_json::to_vec(&entry)?;
        line.push(b'\n');
        // After a line cut short, this entry starts on a line of its own.
        if cut_short(&path)? {
            line.insert(0, b'\n');
        }
        if self.room.mark() + line.len() as u64 > MOST_LOG {
            bail!(
                "the room is full: its log has reached {} MB",
                MOST_LOG / 1024 / 1024
            )
        }
        let mut log = OpenOptions::new()
            .create(true)
            .append(true)
            .mode(PRIVATE_FILE)
            .open(&path)
            .with_context(|| format!("cannot open {}", path.display()))?;
        log.write_all(&line)
            .with_context(|| format!("cannot write {}", path.display()))?;
        Ok(entry)
    }
}

fn read_log(path: &Path) -> Result<Vec<Entry>> {
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("cannot read {}", path.display())),
    };
    // Split as bytes: a line cut inside a letter is not text, and must not
    // hide the lines after it.
    let mut entries = Vec::new();
    for line in BufReader::new(file.take(MOST_LOG)).split(b'\n') {
        let line = line.with_context(|| format!("cannot read {}", path.display()))?;
        entries.extend(serde_json::from_slice::<Entry>(&line).ok());
    }
    Ok(entries)
}

/// Whether the log ends inside a line, as a full disk leaves it.
fn cut_short(path: &Path) -> Result<bool> {
    let mut file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(error) => return Err(error).with_context(|| format!("cannot read {}", path.display())),
    };
    if file.seek(SeekFrom::End(0))? == 0 {
        return Ok(false);
    }
    file.seek(SeekFrom::End(-1))?;
    let mut last = [0];
    file.read_exact(&mut last)?;
    Ok(last != *b"\n")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::agent::AgentKind;
    use crate::core::room::entry::Member;
    use std::os::unix::fs::PermissionsExt;

    fn setup() -> Setup {
        let member = |name: &str| Member {
            name: name.into(),
            agent: AgentKind::Claude,
        };
        Setup {
            topic: "topic".into(),
            members: vec![member("a"), member("b")],
            rounds: 3,
        }
    }

    #[test]
    fn a_room_is_kept_private_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().join("rooms"));
        rooms.open_new("plan", setup()).unwrap();
        let room = rooms.room("plan").unwrap();
        assert_eq!(room.setup, setup());
        let mode = fs::metadata(&room.dir).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }

    #[test]
    fn a_secret_in_the_topic_is_masked_before_it_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let secret = format!("ghp_{}", "a1B2c3D4e5".repeat(4));
        let mut setup = setup();
        setup.topic = format!("who may use {secret} here");
        let room = Rooms::at(dir.path().into())
            .open_new("plan", setup)
            .unwrap();
        assert_eq!(room.setup.topic, "who may use [masked] here");
    }

    #[test]
    fn a_room_is_not_opened_twice_nor_by_a_path() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().to_path_buf());
        rooms.open_new("plan", setup()).unwrap();
        assert!(rooms.open_new("plan", setup()).is_err());
        assert!(rooms.open_new("../out", setup()).is_err());
        assert!(rooms.room("../out").is_err());
    }

    #[test]
    fn a_missing_room_says_how_to_open_it() {
        let dir = tempfile::tempdir().unwrap();
        let error = Rooms::at(dir.path().into()).room("none").unwrap_err();
        assert!(
            error.to_string().contains("envai room open none"),
            "{error}"
        );
    }

    #[test]
    fn an_entry_after_a_line_cut_inside_a_letter_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let room = Rooms::at(dir.path().into()).open_new("r", setup()).unwrap();
        let held = room.hold().unwrap();
        let say = |entries: &[Entry], text| {
            held.add(entries, "a", Kind::Say, Some(Stance::Open), text)
                .unwrap()
        };
        let first = say(&[], "one");
        let mut log = OpenOptions::new()
            .append(true)
            .open(room.dir.join(LOG))
            .unwrap();
        log.write_all(b"{\"text\":\"\xd0").unwrap();
        let second = say(&held.entries().unwrap(), "two");
        assert_eq!(second.id, 2);
        assert_eq!(room.entries().unwrap(), [first, second]);
    }

    #[test]
    fn entries_are_numbered_and_a_broken_line_is_passed_over() {
        let dir = tempfile::tempdir().unwrap();
        let room = Rooms::at(dir.path().into()).open_new("r", setup()).unwrap();
        let held = room.hold().unwrap();
        let first = held
            .add(&[], "a", Kind::Say, Some(Stance::Open), "one")
            .unwrap();
        let mut log = OpenOptions::new()
            .append(true)
            .open(room.dir.join(LOG))
            .unwrap();
        log.write_all(b"{not an entry\n").unwrap();
        let entries = held.entries().unwrap();
        let second = held.add(&entries, "b", Kind::Say, None, "two").unwrap();
        assert_eq!((first.id, second.id), (1, 2));
        assert_eq!(room.entries().unwrap(), vec![first, second]);
        let mode = fs::metadata(room.dir.join(LOG))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }

    #[test]
    fn a_full_log_takes_nothing_more() {
        let dir = tempfile::tempdir().unwrap();
        let room = Rooms::at(dir.path().into()).open_new("r", setup()).unwrap();
        let log = File::create(room.dir.join(LOG)).unwrap();
        log.set_len(MOST_LOG - 10).unwrap();
        let held = room.hold().unwrap();
        let error = held.add(&[], "a", Kind::Say, None, "too much").unwrap_err();
        assert!(error.to_string().contains("full"), "{error}");
    }

    #[test]
    fn a_seat_is_held_by_one_connection_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let room = Rooms::at(dir.path().into()).open_new("r", setup()).unwrap();
        let seat = room.take_seat("a").unwrap();
        assert!(room.take_seat("a").is_err());
        assert!(room.take_seat("b").is_ok());
        drop(seat);
        assert!(room.take_seat("a").is_ok());
    }
}
