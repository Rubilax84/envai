//! The folder an Antigravity conversation ran in. Antigravity records it in
//! `conversations/<id>.db`, an SQLite file, as the first `file://` URI of the
//! protobuf in its `trajectory_metadata_blob` table; nothing else it keeps
//! names the folder of every conversation. The file is read by the system's
//! own `sqlite3`, read-only and with no start-up file of the person's, so
//! envai needs no SQLite of its own; where there is none, a conversation's
//! folder cannot be read and it is found only with `--everywhere`.

use std::ffi::OsString;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use crate::core::bounded;
use crate::core::fsutil::url_path;

const SQLITE: &str = "/usr/bin/sqlite3";
const QUERY: &str = "select hex(data) from trajectory_metadata_blob limit 1";
const FILE_URI: &[u8] = b"file://";
/// How deep messages are looked into: the URI sits two levels down.
const MAX_DEPTH: usize = 8;

/// How long `sqlite3` has to answer before it is taken for not answering.
const SQLITE_WAIT: Duration = Duration::from_secs(2);
/// Far more than the hex of any metadata blob: a URI and a few fields.
const ANSWER_BYTES: usize = 1024 * 1024;

/// What `sqlite3` says of a database that keeps no such blob at all.
const NO_BLOB: &[u8] = b"no such ";

/// The folder the conversation whose database is `db` ran in; none where the
/// database names none.
pub(super) fn workspace(db: &Path) -> io::Result<Option<PathBuf>> {
    if !db.is_absolute() {
        return Ok(None);
    }
    if !db.metadata()?.is_file() {
        return Err(ErrorKind::InvalidData.into());
    }
    let blob = answer(&mut query(db), SQLITE_WAIT)?;
    let uri = blob.and_then(|blob| first_file_uri(&blob, 0));
    Ok(uri.and_then(|uri| folder_of(&uri)))
}

/// The system's `sqlite3` asked for the blob, read-only and with no
/// start-up file.
fn query(db: &Path) -> Command {
    let mut sqlite = Command::new(SQLITE);
    sqlite
        .args([
            "-readonly",
            "-batch",
            "-bail",
            "-noheader",
            "-init",
            "/dev/null",
        ])
        .arg(opened_as(db))
        .arg(QUERY);
    sqlite
}

/// How `sqlite3` is told to open `db`. Antigravity's databases keep a log
/// beside them while they are open, and one whose log is gone is refused by
/// newer versions of `sqlite3` when it may only read. With no log all is in
/// the file, which is then opened as one nobody writes to.
fn opened_as(db: &Path) -> OsString {
    let mut log = db.as_os_str().to_owned();
    log.push("-wal");
    let is_whole = match Path::new(&log).metadata() {
        Ok(log) => log.len() == 0,
        Err(error) => error.kind() == ErrorKind::NotFound,
    };
    match is_whole {
        true => format!("file:{}?immutable=1", url_path(db)).into(),
        false => db.into(),
    }
}

/// The bytes whose hex `command` printed, none where it says there are no
/// such ones; an error unless it ended well within `wait`. What it prints is
/// kept to `ANSWER_BYTES`.
fn answer(command: &mut Command, wait: Duration) -> io::Result<Option<Vec<u8>>> {
    let out = bounded::output(command, wait, ANSWER_BYTES)?;
    if out.status.success() {
        return Ok(std::str::from_utf8(&out.stdout)
            .ok()
            .and_then(|hex| from_hex(hex.trim())));
    }
    match out.stderr.windows(NO_BLOB.len()).any(|at| at == NO_BLOB) {
        true => Ok(None),
        false => Err(io::Error::other("sqlite3 failed")),
    }
}

/// The path a `file://` URI names, its `%XX` escapes decoded; none unless
/// it is absolute and plain text.
fn folder_of(uri: &[u8]) -> Option<PathBuf> {
    let path = percent_decoded(uri.strip_prefix(FILE_URI)?)?;
    let path = String::from_utf8(path).ok()?;
    let plain = !path.chars().any(char::is_control);
    (path.starts_with('/') && plain).then(|| PathBuf::from(path))
}

/// The first length-delimited field, depth first in field order, that
/// starts `file://`; a field that does not parse as a message is a string.
fn first_file_uri(message: &[u8], depth: usize) -> Option<Vec<u8>> {
    let mut rest = message;
    while !rest.is_empty() {
        let key = varint(&mut rest)?;
        match key & 7 {
            0 => {
                varint(&mut rest)?;
            }
            1 => rest = rest.get(8..)?,
            5 => rest = rest.get(4..)?,
            2 => {
                let length = usize::try_from(varint(&mut rest)?).ok()?;
                let body = rest.get(..length)?;
                rest = &rest[length..];
                if body.starts_with(FILE_URI) {
                    return Some(body.to_vec());
                }
                if depth < MAX_DEPTH
                    && let Some(found) = first_file_uri(body, depth + 1)
                {
                    return Some(found);
                }
            }
            _ => return None,
        }
    }
    None
}

fn varint(rest: &mut &[u8]) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, tail) = rest.split_first()?;
        *rest = tail;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|at| u8::from_str_radix(text.get(at..at + 2)?, 16).ok())
        .collect()
}

fn percent_decoded(raw: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(raw.len());
    let mut at = 0;
    while at < raw.len() {
        match raw[at] {
            b'%' => {
                let hex = std::str::from_utf8(raw.get(at + 1..at + 3)?).ok()?;
                out.push(u8::from_str_radix(hex, 16).ok()?);
                at += 3;
            }
            byte => {
                out.push(byte);
                at += 1;
            }
        }
    }
    Some(out)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A database as Antigravity leaves it: its log is kept beside it while
    /// it is open and gone once it is closed.
    #[cfg(target_os = "macos")]
    fn logged(db: &Path, sql: &str) {
        let sql = format!(
            "pragma journal_mode=wal; create table trajectory_metadata_blob(id, data); {sql}"
        );
        let made = Command::new(SQLITE).arg(db).arg(sql).output().unwrap();
        assert!(made.status.success());
        for kept in ["db-wal", "db-shm"] {
            let _ = std::fs::remove_file(db.with_extension(kept));
        }
    }

    /// Where there is no such program, there is nothing to read with.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_closed_database_is_read_whatever_its_path_and_nothing_is_left_beside_it() {
        let dir = tempfile::tempdir().unwrap();
        let odd = dir.path().join("a b?c#d%41é");
        std::fs::create_dir(&odd).unwrap();
        let db = odd.join("x.db");
        let uri = b"file:///w/app";
        let blob = [&[10, uri.len() as u8], uri.as_slice()].concat();
        let hex: String = blob.iter().map(|byte| format!("{byte:02X}")).collect();
        logged(
            &db,
            &format!("insert into trajectory_metadata_blob values (1, X'{hex}')"),
        );
        for _ in 0..2 {
            assert_eq!(workspace(&db).unwrap(), Some("/w/app".into()));
        }
        assert_eq!(std::fs::read_dir(&odd).unwrap().count(), 1);
    }

    #[test]
    fn a_database_is_opened_as_unwritten_only_where_its_log_holds_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("x.db");
        let whole = OsString::from(format!("file:{}?immutable=1", db.display()));
        assert_eq!(opened_as(&db), whole);
        let log = dir.path().join("x.db-wal");
        std::fs::write(&log, "").unwrap();
        assert_eq!(opened_as(&db), whole);
        std::fs::write(&log, "news").unwrap();
        assert_eq!(opened_as(&db), db);
        // What cannot be looked at may hold something.
        std::fs::remove_file(&log).unwrap();
        std::os::unix::fs::symlink(&log, &log).unwrap();
        assert_eq!(opened_as(&db), db);
    }

    /// A length-delimited field `number` holding `body`.
    pub(crate) fn field(number: u8, body: &[u8]) -> Vec<u8> {
        let mut out = vec![number << 3 | 2];
        let mut length = body.len();
        while length >= 0x80 {
            out.push((length as u8 & 0x7f) | 0x80);
            length >>= 7;
        }
        out.push(length as u8);
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn the_first_file_uri_is_found_depth_first_past_other_fields() {
        let mut inner = vec![0x08, 0x96, 0x01];
        inner.extend([0x11, 1, 2, 3, 4, 5, 6, 7, 8, 0x1d, 1, 2, 3, 4]);
        inner.extend(field(2, b"not a uri"));
        inner.extend(field(3, b"file:///Users/someone/work%20dir/app"));
        let mut blob = field(1, b"\x0a\x03abc");
        blob.extend(field(2, &inner));
        blob.extend(field(3, b"file:///elsewhere"));
        let uri = first_file_uri(&blob, 0).unwrap();
        assert_eq!(
            folder_of(&uri),
            Some(PathBuf::from("/Users/someone/work dir/app"))
        );
    }

    #[test]
    fn a_long_uri_s_length_takes_two_bytes() {
        let long = format!("file:///{}", "d/".repeat(100));
        let blob = field(1, &field(1, long.as_bytes()));
        assert_eq!(first_file_uri(&blob, 0).unwrap(), long.as_bytes());
    }

    #[test]
    fn broken_or_missing_uris_name_no_folder() {
        assert_eq!(first_file_uri(&[], 0), None);
        assert_eq!(first_file_uri(&[0x0a, 0x09, b'f'], 0), None);
        assert_eq!(first_file_uri(&[0x0b], 0), None);
        assert_eq!(first_file_uri(&[0x08, 0xff], 0), None);
        assert_eq!(first_file_uri(&field(1, b"https://x"), 0), None);
        let deep = (0..=MAX_DEPTH).fold(field(1, b"file:///deep"), |inner, _| field(1, &inner));
        assert_eq!(first_file_uri(&deep, 0), None);
        assert_eq!(folder_of(b"file://relative"), None);
        assert_eq!(folder_of(b"file:///a%0Ab"), None);
        assert_eq!(folder_of(b"file:///a%zz"), None);
        assert_eq!(folder_of(b"file:///a%2"), None);
        assert_eq!(folder_of(b"file:///a%FF"), None);
        assert_eq!(from_hex("0"), None);
        assert_eq!(from_hex("zz"), None);
        assert_eq!(from_hex("0aff"), Some(vec![0x0a, 0xff]));
    }

    fn sh(script: &str) -> Command {
        let mut command = Command::new("/bin/sh");
        command.args(["-c", script]);
        command
    }

    #[test]
    fn an_answer_is_its_hex_or_that_there_is_none_and_a_failure_is_neither() {
        let wait = Duration::from_secs(5);
        assert_eq!(
            answer(&mut sh("printf '6869\\n'"), wait).unwrap(),
            Some(b"hi".to_vec())
        );
        assert_eq!(answer(&mut sh("printf zz"), wait).unwrap(), None);
        assert_eq!(answer(&mut sh("printf ''"), wait).unwrap(), Some(vec![]));
        let without = "echo 'Error: in prepare, no such table: t' >&2; exit 1";
        assert_eq!(answer(&mut sh(without), wait).unwrap(), None);
        let locked = "printf 6869; echo 'database is locked' >&2; exit 5";
        assert!(answer(&mut sh(locked), wait).is_err());
        assert!(answer(&mut Command::new("/nonexistent/sqlite3"), wait).is_err());
    }

    #[test]
    fn an_sqlite3_past_its_time_is_killed() {
        let started = std::time::Instant::now();
        let late = answer(&mut sh("printf 6869; sleep 5"), Duration::from_millis(100));
        assert!(late.is_err());
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn a_database_that_is_not_there_or_not_absolute_names_no_folder() {
        assert_eq!(workspace(Path::new("relative.db")).unwrap(), None);
        assert!(workspace(Path::new("/nonexistent/x.db")).is_err());
        assert!(workspace(Path::new("/tmp")).is_err(), "a folder");
    }
}
