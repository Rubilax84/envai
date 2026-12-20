//! The log is the history. A reader keeps its own place between polls.
use std::fs::{self, File, Metadata};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use anyhow::{Context, Result};

use super::entry::Entry;
use super::store::{LOG, MOST_LOG, Room};

#[derive(Clone, Default)]
pub struct Tail {
    pub name: String,
    /// Full, unformatted topic for the dashboard reader.
    pub topic: String,
    pub turn_limit: u32,
    /// Length on the opened handle before reading, including a torn line.
    pub mark: u64,
    /// Raw entries. Use printable_text when drawing them.
    pub entries: Vec<Entry>,
    file: Option<(u64, u64)>,
    /// Byte just after the last newline, including skipped malformed lines.
    offset: u64,
}

fn identity(meta: &Metadata) -> (u64, u64) {
    (meta.dev(), meta.ino())
}

impl Tail {
    pub(super) fn unchanged(&self, path: &Path) -> bool {
        match fs::metadata(path) {
            Ok(meta) => Some(identity(&meta)) == self.file && meta.len() == self.mark,
            Err(e) => e.kind() == ErrorKind::NotFound && self.file.is_none(),
        }
    }

    pub fn refresh(&mut self, room: &Room) -> Result<()> {
        let path = room.dir.join(LOG);
        self.read(&path)
            .with_context(|| format!("cannot read {}", path.display()))?;
        self.name.clone_from(&room.name);
        Ok(())
    }

    fn read(&mut self, path: &Path) -> std::io::Result<()> {
        let mut file = match File::open(path) {
            Ok(file) => file,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                *self = Self::default();
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        let meta = file.metadata()?;
        let id = identity(&meta);
        let mark = meta.len();
        if self.file != Some(id) || mark < self.offset {
            self.entries.clear();
            self.offset = 0;
            self.file = Some(id);
        } else if mark == self.mark {
            // A torn suffix cannot become a complete line without growing.
            return Ok(());
        }
        let remaining = mark.min(MOST_LOG) - self.offset;
        if remaining > 0 {
            file.seek(SeekFrom::Start(self.offset))?;
            let mut bytes = Vec::new();
            file.take(remaining).read_to_end(&mut bytes)?;
            #[cfg(test)]
            BYTES.set(BYTES.get() + bytes.len());
            for line in bytes.split_inclusive(|&b| b == b'\n') {
                if !line.ends_with(b"\n") {
                    break;
                }
                self.entries
                    .extend(serde_json::from_slice::<Entry>(line).ok());
                self.offset += line.len() as u64;
            }
        }
        self.mark = mark;
        Ok(())
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::room::{entry::Kind, list::setup, store::Rooms};
    use std::io::Write;

    fn line(id: u64) -> String {
        let entry = Entry {
            id,
            at: id,
            from: "a".into(),
            kind: Kind::Say,
            stance: None,
            text: "hello".into(),
        };
        serde_json::to_string(&entry).unwrap()
    }

    #[test]
    fn complete_lines_only_and_no_reread() {
        let dir = tempfile::tempdir().unwrap();
        let room = Rooms::at(dir.path().into()).open_new("r", setup()).unwrap();
        let path = room.dir.join(LOG);
        let mut tail = Tail::default();
        tail.refresh(&room).unwrap();
        let unknown = line(1).replace("\"say\"", "\"future\"");
        fs::write(&path, format!("{unknown}\n{}\n", line(2))).unwrap();
        tail.refresh(&room).unwrap();
        assert_eq!(tail.entries.len(), 1);
        assert_eq!(tail.entries[0].id, 2);
        let before = tail.offset;
        BYTES.set(0);
        tail.refresh(&room).unwrap();
        assert_eq!(BYTES.get(), 0);
        let mut out = fs::OpenOptions::new().append(true).open(&path).unwrap();
        write!(out, "{}", line(3)).unwrap();
        tail.refresh(&room).unwrap();
        assert_eq!(BYTES.get(), line(3).len());
        assert_eq!(tail.entries.len(), 1);
        assert_eq!(tail.offset, before);
        BYTES.set(0);
        tail.refresh(&room).unwrap();
        assert_eq!(BYTES.get(), 0);
        assert_eq!(room.entries().unwrap(), tail.entries);
        writeln!(out).unwrap();
        tail.refresh(&room).unwrap();
        assert_eq!(tail.entries[1].id, 3);
        assert_eq!(tail.offset, room.mark());
        assert_eq!(room.entries().unwrap(), tail.entries);
    }

    #[test]
    fn truncation_and_same_length_replacement() {
        let dir = tempfile::tempdir().unwrap();
        let room = Rooms::at(dir.path().into()).open_new("r", setup()).unwrap();
        let path = room.dir.join(LOG);
        let mut tail = Tail::default();
        fs::write(&path, format!("{}\n{}\n", line(1), line(2))).unwrap();
        tail.refresh(&room).unwrap();
        fs::write(&path, format!("{}\n", line(3))).unwrap();
        tail.refresh(&room).unwrap();
        assert_eq!(tail.entries.len(), 1);
        assert_eq!(tail.entries[0].id, 3);
        let other = room.dir.join("other");
        fs::write(&other, format!("{}\n", line(4))).unwrap();
        fs::rename(other, &path).unwrap();
        tail.refresh(&room).unwrap();
        assert_eq!(tail.entries[0].id, 4);
        fs::remove_file(path).unwrap();
        tail.refresh(&room).unwrap();
        assert!(tail.entries.is_empty());
    }

    #[test]
    fn bound_is_for_the_whole_file() {
        let dir = tempfile::tempdir().unwrap();
        let room = Rooms::at(dir.path().into()).open_new("r", setup()).unwrap();
        let mut log = File::create(room.dir.join(LOG)).unwrap();
        writeln!(log, "{}", line(1)).unwrap();
        let mut tail = Tail::default();
        tail.refresh(&room).unwrap();
        log.seek(SeekFrom::Start(MOST_LOG - 1)).unwrap();
        writeln!(log, "\n{}", line(2)).unwrap();
        tail.refresh(&room).unwrap();
        assert_eq!(tail.entries.len(), 1);
        assert_eq!(tail.offset, MOST_LOG);
    }
}
