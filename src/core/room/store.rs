//! Where a room is kept: a folder only its owner can enter, with the setup in
//! `room.json` and what was said in `log.jsonl`, one entry a line, only ever
//! added to. Several agents' servers write it at once, so every change is
//! made under the kernel's lock on `lock`.

use std::fs::{self, DirBuilder, File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, anyhow, bail};

use super::entry::{Entry, Kind, Setup, Stance, checked_name};
use super::review::Review;
use super::tail::Tail;
use crate::core::fsutil::{
    PRIVATE_DIR, PRIVATE_FILE, lock_file, private_dir, temp_sibling, write_atomic,
};
use crate::core::recall::mask::mask_discussion;

const SETUP: &str = "room.json";
pub(super) const LOG: &str = "log.jsonl";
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

    /// A new room, made whole before it has its name: of several opened by
    /// one name at once, one is. One of the same name is not replaced, nor is
    /// any folder with something in it. What looks like a secret in the topic
    /// or in why a review was opened is masked, as in what is said later.
    pub fn open_new(&self, name: &str, setup: Setup) -> Result<Room> {
        // Checked as it is kept: what is masked may have grown.
        let topic = mask_discussion(&setup.topic);
        let review = setup.review.map(Review::masked);
        let setup = Setup {
            topic,
            review,
            ..setup
        };
        let setup = setup.checked()?;
        let dir = self.dir.join(checked_name(name)?);
        private_dir(&self.dir)?;
        let made = Unnamed::beside(&dir)?;
        write_atomic(&made.0.join(SETUP), &serde_json::to_vec_pretty(&setup)?)?;
        if let Err(error) = made.name(&dir) {
            return Err(refused(name, &dir, error));
        }
        Ok(Room {
            name: name.into(),
            dir,
            setup,
        })
    }

    /// What in the folder has a name a room may have, not looked into; none
    /// where the folder is not there yet.
    pub fn names(&self) -> Result<Vec<String>> {
        let unreadable = || format!("cannot read {}", self.dir.display());
        let items = match fs::read_dir(&self.dir) {
            Ok(items) => items,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(error).with_context(unreadable),
        };
        let mut names = Vec::new();
        for item in items {
            let name = item.with_context(unreadable)?.file_name();
            names.extend(name.into_string().ok());
        }
        names.retain(|name| checked_name(name).is_ok());
        Ok(names)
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

/// A room's folder that has no name yet; gone again where it is given none.
struct Unnamed(PathBuf);

impl Unnamed {
    fn beside(dir: &Path) -> Result<Self> {
        let own = temp_sibling(dir);
        DirBuilder::new()
            .mode(PRIVATE_DIR)
            .create(&own)
            .with_context(|| format!("cannot create {}", own.display()))?;
        Ok(Self(own))
    }

    /// The system puts it in the place of an empty folder, as a run stopped
    /// half way left one, and of nothing else.
    fn name(self, dir: &Path) -> io::Result<()> {
        fs::rename(&self.0, dir)
    }
}

impl Drop for Unnamed {
    fn drop(&mut self) {
        let _ = fs::remove_file(self.0.join(SETUP));
        let _ = fs::remove_dir(&self.0);
    }
}

/// Why a room did not get its name: there is one, or something else is there.
fn refused(name: &str, dir: &Path, error: io::Error) -> anyhow::Error {
    let in_the_way = [
        ErrorKind::DirectoryNotEmpty,
        ErrorKind::AlreadyExists,
        ErrorKind::NotADirectory,
    ];
    if !in_the_way.contains(&error.kind()) {
        return anyhow::Error::from(error).context(format!("cannot create {}", dir.display()));
    }
    if dir.join(SETUP).exists() {
        return anyhow!("there is a room called {name} already");
    }
    anyhow!(
        "{dir} is in the way and has no {SETUP}, so it is no room envai can go on with; \
         nothing in it was changed. Move it elsewhere, or take another name",
        dir = dir.display()
    )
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
    file: File,
}

/// Given up by word: a program just being started holds the same open file
/// for a moment, and closing this one alone would leave the seat taken.
impl Drop for Seat {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

/// Why a member cannot take the seat somebody is in.
pub fn seat_taken(name: &str) -> anyhow::Error {
    anyhow!("{name} is in the room already, from another connection")
}

impl Room {
    /// Everything said so far. A line that is not an entry (one cut short
    /// by a full disk) is passed over.
    pub fn entries(&self) -> Result<Vec<Entry>> {
        read_log(self).map(|log| log.entries)
    }

    /// How far the log has grown: it changes whenever something is said.
    pub fn mark(&self) -> u64 {
        log_mark(&self.dir.join(LOG)).unwrap_or_default()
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
        self.seat_if_free(name)?.ok_or_else(|| seat_taken(name))
    }

    /// The seat of the member `name`, or none while somebody is in it. A
    /// seat that cannot be opened is an error: waiting would not free it.
    pub fn seat_if_free(&self, name: &str) -> Result<Option<Seat>> {
        let dir = self.dir.join(SEATS);
        private_dir(&dir)?;
        let path = dir.join(checked_name(name)?);
        let file = lock_file(&path).with_context(|| format!("cannot open {}", path.display()))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(Seat { file })),
            Err(TryLockError::WouldBlock) => Ok(None),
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

pub(super) fn log_mark(path: &Path) -> io::Result<u64> {
    match fs::metadata(path) {
        Ok(found) => Ok(found.len()),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(0),
        Err(e) => Err(e),
    }
}

pub(super) fn read_log(room: &Room) -> Result<Tail> {
    let mut log = Tail::default();
    log.refresh(room)?;
    Ok(log)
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
            turn_limit: 5,
            review: None,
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
    fn a_topic_too_long_once_masked_opens_no_room_and_takes_no_name() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().join("rooms"));
        let long = |len: usize| {
            let topic = "token: x\n";
            format!(
                "{topic}{}",
                "a ".repeat(len)[..len - topic.len()].to_owned()
            )
        };
        let with = |topic: String| Setup { topic, ..setup() };
        let most = crate::core::room::entry::MOST_TEXT;
        assert!(mask_discussion(&long(most)).len() > most);
        let error = rooms.open_new("plan", with(long(most))).unwrap_err();
        assert!(error.to_string().contains("longer than"), "{error}");
        assert!(!rooms.dir().join("plan").exists());
        let grows = mask_discussion(&long(most)).len() - most;
        rooms.open_new("plan", with(long(most - grows))).unwrap();
        assert_eq!(rooms.room("plan").unwrap().setup.topic.len(), most);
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
    fn a_secret_in_why_a_review_was_opened_is_masked_before_it_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        let secret = format!("ghp_{}", "a1B2c3D4e5".repeat(4));
        let review = Review {
            root: "plan".into(),
            number: 2,
            follows: "plan".into(),
            fact: format!("{secret} leaked"),
            asked: Some(format!("drop {secret}")),
            by: crate::core::room::review::By::Program,
        };
        let review = Some(review);
        rooms
            .open_new("plan.2", Setup { review, ..setup() })
            .unwrap();
        let kept = fs::read_to_string(rooms.dir().join("plan.2").join(SETUP)).unwrap();
        assert!(!kept.contains(&secret), "{kept}");
        let kept = rooms.room("plan.2").unwrap().setup.review.unwrap();
        assert_eq!(kept.fact, "[masked] leaked");
        assert_eq!(kept.asked.as_deref(), Some("drop [masked]"));
    }

    #[test]
    fn the_names_in_the_folder_are_those_a_room_may_have() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().join("rooms"));
        assert!(rooms.names().unwrap().is_empty(), "no folder yet");
        fs::write(rooms.dir(), "").unwrap();
        let said = rooms.names().unwrap_err().to_string();
        assert!(said.starts_with("cannot read "), "{said}");
        fs::remove_file(rooms.dir()).unwrap();
        rooms.open_new("plan", setup()).unwrap();
        fs::write(rooms.dir().join("plan.2"), "").unwrap();
        fs::write(rooms.dir().join(".hidden"), "").unwrap();
        let mut names = rooms.names().unwrap();
        names.sort();
        assert_eq!(names, ["plan", "plan.2"]);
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

    fn names_in(dir: &Path) -> Vec<String> {
        let entries = fs::read_dir(dir).unwrap().flatten();
        let names = entries.map(|entry| entry.file_name().into_string().unwrap());
        names.collect()
    }

    #[test]
    fn of_many_rooms_opened_by_one_name_at_once_one_is() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().join("rooms"));
        let at_once = std::sync::Barrier::new(12);
        for round in 0..25 {
            let name = format!("r{round}");
            let opened: Vec<_> = std::thread::scope(|scope| {
                let open = |topic: String| {
                    let (rooms, at_once, name) = (&rooms, &at_once, &name);
                    scope.spawn(move || {
                        at_once.wait();
                        let setup = Setup { topic, ..setup() };
                        rooms.open_new(name, setup)
                    })
                };
                let running: Vec<_> = (0..12).map(|n| open(n.to_string())).collect();
                running.into_iter().map(|one| one.join().unwrap()).collect()
            });
            let won: Vec<_> = opened.iter().flatten().collect();
            assert_eq!(won.len(), 1);
            assert_eq!(rooms.room(&name).unwrap().setup, won[0].setup);
            for error in opened.iter().filter_map(|it| it.as_ref().err()) {
                assert!(error.to_string().contains("already"), "{error:#}");
            }
        }
        assert_eq!(names_in(rooms.dir()).len(), 25, "nothing left beside");
    }

    #[test]
    fn an_empty_folder_left_behind_does_not_keep_the_name() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("plan")).unwrap();
        let rooms = Rooms::at(dir.path().into());
        assert!(rooms.room("plan").is_err());
        rooms.open_new("plan", setup()).unwrap();
        assert_eq!(rooms.room("plan").unwrap().setup, setup());
        let mode = fs::metadata(dir.path().join("plan")).unwrap().permissions();
        assert_eq!(mode.mode() & 0o777, 0o700);
    }

    #[test]
    fn what_is_in_the_way_of_a_room_is_kept_and_told() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        fs::create_dir(dir.path().join("plan")).unwrap();
        fs::write(dir.path().join("plan/log.jsonl"), "said").unwrap();
        fs::write(dir.path().join("file"), "a person's").unwrap();
        fs::create_dir(dir.path().join("empty")).unwrap();
        std::os::unix::fs::symlink("empty", dir.path().join("link")).unwrap();
        for name in ["plan", "file", "link"] {
            let error = rooms.open_new(name, setup()).unwrap_err().to_string();
            assert!(error.contains("is in the way"), "{error}");
            assert!(error.contains(name), "{error}");
        }
        let log = fs::read_to_string(dir.path().join("plan/log.jsonl"));
        assert_eq!(log.unwrap(), "said");
        let file = fs::read_to_string(dir.path().join("file"));
        assert_eq!(file.unwrap(), "a person's");
        assert!(dir.path().join("link").is_symlink());
        assert_eq!(names_in(dir.path()).len(), 4, "nothing left beside");
    }

    #[test]
    fn rooms_that_cannot_be_written_say_so() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().join("rooms"));
        fs::create_dir(rooms.dir()).unwrap();
        fs::set_permissions(rooms.dir(), fs::Permissions::from_mode(0o500)).unwrap();
        let error = rooms.open_new("plan", setup()).unwrap_err();
        fs::set_permissions(rooms.dir(), fs::Permissions::from_mode(0o700)).unwrap();
        assert!(error.to_string().contains("cannot create"), "{error:#}");
        let gone = io::Error::from(ErrorKind::PermissionDenied);
        let told = refused("plan", Path::new("/r/plan"), gone);
        assert_eq!(told.to_string(), "cannot create /r/plan");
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
        let held_by_a_child = seat.file.try_clone().unwrap();
        drop(seat);
        assert!(room.take_seat("a").is_ok());
        drop(held_by_a_child);
    }
}
