//! A skill envai puts into an agent's skills folder: `<root>/<name>/SKILL.md`.
//! Beside it envai keeps a record of what it wrote (the SHA-256 of the file),
//! which is how it tells its own untouched copy from one a person wrote or
//! edited. Only the first is ever replaced or removed; a skills folder, a
//! skill's folder or a file in it that is a link is never written through,
//! since skills folders are often links into a shared base or a repository.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use anyhow::Error;
use sha2::{Digest, Sha256};

use crate::core::agent::AgentKind;
use crate::core::antigravity::GLOBAL_SKILLS;
use crate::core::fsutil::write_readable;
use crate::core::plain_file;

/// The skill's file in its folder.
const FILE: &str = "SKILL.md";
/// What envai wrote there, beside it.
pub const RECORD: &str = ".envai-installed";
/// Claude's and Codex's, in the profile's own folder.
const PROFILE_FOLDER: &str = "skills";
/// The most a program's skill may be.
pub const MOST_BYTES: usize = 256 * 1024;
/// What opens and closes a skill's front matter.
const FENCE: &str = "---";

/// Why a file was left as it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// This path is a link (to a folder, a file or nowhere): not written
    /// through, not replaced.
    Linked(PathBuf),
    /// envai wrote it and somebody changed it since.
    Edited,
    /// Nothing of envai's says it wrote it, and it is not the text.
    Theirs,
}

/// What an install or a removal did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    Written,
    /// Already as it should be: nothing was written (or only the record).
    Current,
    Removed,
    /// Nothing of envai's was there.
    Absent,
    Kept(Why),
    /// Something could not be read or written, and why: left as it is.
    Failed(String),
}

/// Where a skill stands, for the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Current,
    /// envai's own, untouched, of another text than today's.
    Older,
    Missing,
    /// A link, an edited or somebody's file: the person's, said nothing about.
    Kept,
}

/// What lies in a skill's folder, judged.
enum Seen {
    Nothing,
    /// The record says envai wrote exactly these bytes.
    Ours(Vec<u8>),
    /// A file and no record.
    Unrecorded(Vec<u8>),
    /// A record that is not this file's hash.
    Edited(Vec<u8>),
}

/// The skills folder of the agent of the profile at `profile_home`; `home`
/// is the person's. Antigravity has one for every profile.
pub fn root_of(agent: AgentKind, profile_home: &Path, home: &Path) -> PathBuf {
    match agent {
        AgentKind::Claude | AgentKind::Codex => profile_home.join(PROFILE_FOLDER),
        AgentKind::Antigravity => home.join(GLOBAL_SKILLS),
    }
}

/// `text` as the skill `name` in `root`, where it is not already, unless
/// the file there is somebody's.
pub fn install(root: &Path, name: &str, text: &str) -> Done {
    if let Some(refused) = refuse_name(name) {
        return refused;
    }
    let seen = match look(root, name) {
        Ok(seen) => seen,
        Err(done) => return done,
    };
    match seen {
        Seen::Nothing => put(root, name, text, None),
        Seen::Ours(bytes) if bytes == text.as_bytes() => Done::Current,
        Seen::Ours(bytes) => put(root, name, text, Some(&bytes)),
        // A file that is the text is envai's whatever the record says: an
        // update cut short between the file and its record leaves just that.
        Seen::Unrecorded(bytes) | Seen::Edited(bytes) if bytes == text.as_bytes() => {
            match write_readable(&record_of(root, name), recorded(&bytes).as_bytes()) {
                Ok(()) => Done::Current,
                Err(error) => failed(error),
            }
        }
        Seen::Unrecorded(_) => Done::Kept(Why::Theirs),
        Seen::Edited(_) => Done::Kept(Why::Edited),
    }
}

/// envai's own untouched copy taken out, and its folder if that is empty
/// then; whatever else a person keeps there stays.
pub fn remove(root: &Path, name: &str) -> Done {
    if let Some(refused) = refuse_name(name) {
        return refused;
    }
    match look(root, name) {
        Err(done) => done,
        Ok(Seen::Nothing) => {
            // A record whose file the person deleted is envai's to clear,
            // and its folder with it; a folder envai left nothing in is not.
            if fs::remove_file(record_of(root, name)).is_ok() {
                let _ = fs::remove_dir(root.join(name));
            }
            Done::Absent
        }
        Ok(Seen::Ours(bytes)) => take_out(root, name, &bytes),
        Ok(Seen::Unrecorded(_)) => Done::Kept(Why::Theirs),
        Ok(Seen::Edited(_)) => Done::Kept(Why::Edited),
    }
}

/// envai's copy, judged to hold `judged`, deleted unless it holds something
/// else by now.
fn take_out(root: &Path, name: &str, judged: &[u8]) -> Done {
    let (file, record) = (file_of(root, name), record_of(root, name));
    if plain_file::bytes(&file).ok().as_deref() != Some(judged) {
        return changed();
    }
    let gone = fs::remove_file(&file).and_then(|()| match fs::remove_file(&record) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        other => other,
    });
    if let Err(error) = gone {
        return Done::Failed(error.to_string());
    }
    // Fails while anything else is in the folder: that is the point.
    let _ = fs::remove_dir(root.join(name));
    Done::Removed
}

/// Where the skill stands against `text`, what it should be today.
pub fn state(root: &Path, name: &str, text: &str) -> State {
    match look(root, name) {
        Ok(Seen::Nothing) => State::Missing,
        Ok(Seen::Ours(bytes)) if bytes == text.as_bytes() => State::Current,
        Ok(Seen::Ours(_)) => State::Older,
        Ok(Seen::Unrecorded(bytes) | Seen::Edited(bytes)) if bytes == text.as_bytes() => {
            State::Current
        }
        Ok(Seen::Unrecorded(_) | Seen::Edited(_)) | Err(_) => State::Kept,
    }
}

/// What a program printed, taken as the skill `name` only if it is text of
/// a sane size that opens with front matter naming that skill: a program
/// that prints anything else is not given a place among an agent's skills.
pub fn checked(name: &str, bytes: &[u8]) -> Option<String> {
    if bytes.len() > MOST_BYTES {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    let body = text.strip_prefix("---\n")?;
    let named = format!("name: {name}");
    let mut front = Vec::new();
    let mut closed = false;
    for line in body.lines() {
        if line == FENCE {
            closed = true;
            break;
        }
        front.push(line);
    }
    (closed && front.contains(&named.as_str())).then(|| text.to_owned())
}

fn refuse_name(name: &str) -> Option<Done> {
    let bad = name.is_empty() || name.contains(['/', '\\']) || name.contains("..");
    bad.then(|| Done::Failed(format!("{name:?} is not a name for a skill")))
}

pub fn file_of(root: &Path, name: &str) -> PathBuf {
    root.join(name).join(FILE)
}

fn record_of(root: &Path, name: &str) -> PathBuf {
    root.join(name).join(RECORD)
}

fn recorded(bytes: &[u8]) -> String {
    format!("{}\n", hex::encode(Sha256::digest(bytes)))
}

fn failed(error: Error) -> Done {
    Done::Failed(format!("{error:#}"))
}

fn changed() -> Done {
    Done::Failed("it changed while envai was changing it; nothing was written, try again".into())
}

/// What is in the skill's folder, or why it is not to be touched.
fn look(root: &Path, name: &str) -> Result<Seen, Done> {
    let dir = root.join(name);
    let (file, record) = (file_of(root, name), record_of(root, name));
    for path in [root, dir.as_path(), file.as_path(), record.as_path()] {
        if fs::symlink_metadata(path).is_ok_and(|found| found.is_symlink()) {
            return Err(Done::Kept(Why::Linked(path.to_owned())));
        }
    }
    let bytes = match plain_file::bytes(&file) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Seen::Nothing),
        Err(error) => {
            return Err(Done::Failed(format!(
                "cannot read {}: {error}",
                file.display()
            )));
        }
    };
    match plain_file::text(&record) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Seen::Unrecorded(bytes)),
        Err(error) => Err(Done::Failed(format!(
            "cannot read {}: {error}",
            record.display()
        ))),
        Ok(said) if said.trim() == recorded(&bytes).trim() => Ok(Seen::Ours(bytes)),
        Ok(_) => Ok(Seen::Edited(bytes)),
    }
}

/// The file, then the record. A failure between the two leaves a file and
/// no record, which the next install takes up as envai's when it is the
/// text. `before` is what the file held when it was judged: one that is
/// something else by now is not written over.
fn put(root: &Path, name: &str, text: &str, before: Option<&[u8]>) -> Done {
    let file = file_of(root, name);
    if let Err(error) = fs::create_dir_all(root.join(name)) {
        return Done::Failed(format!(
            "cannot create {}: {error}",
            root.join(name).display()
        ));
    }
    match (plain_file::bytes(&file), before) {
        (Ok(now), Some(before)) if now == before => {}
        (Err(error), None) if error.kind() == ErrorKind::NotFound => {}
        _ => return changed(),
    }
    let written = write_readable(&file, text.as_bytes()).and_then(|()| {
        write_readable(&record_of(root, name), recorded(text.as_bytes()).as_bytes())
    });
    match written {
        Ok(()) => Done::Written,
        Err(error) => failed(error),
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

    use tempfile::TempDir;

    use super::*;

    const NAME: &str = "demo";
    const TEXT: &str = "---\nname: demo\n---\nbody\n";
    const OTHER: &str = "---\nname: demo\n---\nnewer body\n";

    fn world() -> (TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("skills");
        (dir, root)
    }

    fn file(root: &Path) -> PathBuf {
        file_of(root, NAME)
    }

    fn read(path: &Path) -> String {
        fs::read_to_string(path).unwrap()
    }

    fn inode(path: &Path) -> u64 {
        fs::metadata(path).unwrap().ino()
    }

    /// A skill of envai's own, as `install` leaves it.
    fn ours(root: &Path, text: &str) {
        assert_eq!(install(root, NAME, text), Done::Written);
    }

    fn linked(to: &Path, at: &Path) {
        fs::create_dir_all(at.parent().unwrap()).unwrap();
        symlink(to, at).unwrap();
    }

    #[test]
    fn the_root_of_each_agent_is_in_its_own_place() {
        let (profile, home) = (Path::new("/p/home"), Path::new("/h"));
        assert_eq!(
            root_of(AgentKind::Claude, profile, home),
            Path::new("/p/home/skills")
        );
        assert_eq!(
            root_of(AgentKind::Codex, profile, home),
            Path::new("/p/home/skills")
        );
        assert_eq!(
            root_of(AgentKind::Antigravity, profile, home),
            Path::new("/h/.gemini/config/skills")
        );
    }

    #[test]
    fn a_linked_root_is_not_written_through() {
        let (dir, root) = world();
        let real = dir.path().join("shared");
        fs::create_dir_all(&real).unwrap();
        linked(&real, &root);
        assert_eq!(install(&root, NAME, TEXT), Done::Kept(Why::Linked(root)));
        assert_eq!(fs::read_dir(&real).unwrap().count(), 0);
    }

    #[test]
    fn a_dangling_linked_root_is_left_alone_too() {
        let (dir, root) = world();
        linked(&dir.path().join("nowhere"), &root);
        assert_eq!(
            install(&root, NAME, TEXT),
            Done::Kept(Why::Linked(root.clone()))
        );
        assert!(!dir.path().join("nowhere").exists());
    }

    #[test]
    fn a_linked_folder_is_not_written_through() {
        let (dir, root) = world();
        let real = dir.path().join("elsewhere");
        fs::create_dir_all(&real).unwrap();
        linked(&real, &root.join(NAME));
        assert_eq!(
            install(&root, NAME, TEXT),
            Done::Kept(Why::Linked(root.join(NAME)))
        );
        assert_eq!(fs::read_dir(&real).unwrap().count(), 0);
    }

    #[test]
    fn a_linked_file_is_not_replaced() {
        let (dir, root) = world();
        let real = dir.path().join("mine.md");
        fs::write(&real, "mine").unwrap();
        linked(&real, &file(&root));
        assert_eq!(
            install(&root, NAME, TEXT),
            Done::Kept(Why::Linked(file(&root)))
        );
        assert_eq!(read(&real), "mine");
        assert!(file(&root).is_symlink());
    }

    #[test]
    fn a_linked_record_is_not_replaced() {
        let (dir, root) = world();
        ours(&root, TEXT);
        let record = record_of(&root, NAME);
        let real = dir.path().join("record");
        fs::rename(&record, &real).unwrap();
        symlink(&real, &record).unwrap();
        assert_eq!(
            install(&root, NAME, OTHER),
            Done::Kept(Why::Linked(record.clone()))
        );
        assert_eq!(read(&file(&root)), TEXT);
        assert_eq!(remove(&root, NAME), Done::Kept(Why::Linked(record)));
        assert!(file(&root).exists());
    }

    #[test]
    fn a_linked_path_is_not_removed() {
        let (dir, root) = world();
        let real = dir.path().join("shared");
        ours(&real, TEXT);
        linked(&real, &root);
        assert_eq!(remove(&root, NAME), Done::Kept(Why::Linked(root)));
        assert_eq!(read(&file(&real)), TEXT);
    }

    #[test]
    fn a_skill_not_there_is_written_with_its_record() {
        let (_dir, root) = world();
        assert_eq!(install(&root, NAME, TEXT), Done::Written);
        assert_eq!(read(&file(&root)), TEXT);
        assert_eq!(read(&record_of(&root, NAME)), recorded(TEXT.as_bytes()));
        assert_eq!(recorded(b"").len(), 65, "64 hex digits and a newline");
        let mode = |path: PathBuf| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(file(&root)), 0o644);
        assert_eq!(mode(record_of(&root, NAME)), 0o644);
    }

    #[test]
    fn the_same_text_again_writes_nothing() {
        let (_dir, root) = world();
        ours(&root, TEXT);
        let (before, record) = (inode(&file(&root)), inode(&record_of(&root, NAME)));
        assert_eq!(install(&root, NAME, TEXT), Done::Current);
        assert_eq!(inode(&file(&root)), before);
        assert_eq!(inode(&record_of(&root, NAME)), record);
    }

    #[test]
    fn an_older_text_of_envais_own_is_replaced_with_its_record() {
        let (_dir, root) = world();
        ours(&root, TEXT);
        assert_eq!(install(&root, NAME, OTHER), Done::Written);
        assert_eq!(read(&file(&root)), OTHER);
        assert_eq!(read(&record_of(&root, NAME)), recorded(OTHER.as_bytes()));
        assert_eq!(remove(&root, NAME), Done::Removed, "the new record fits");
    }

    #[test]
    fn a_file_with_the_text_and_no_record_is_adopted_as_it_is() {
        let (_dir, root) = world();
        fs::create_dir_all(root.join(NAME)).unwrap();
        fs::write(file(&root), TEXT).unwrap();
        let before = inode(&file(&root));
        assert_eq!(install(&root, NAME, TEXT), Done::Current);
        assert_eq!(inode(&file(&root)), before, "only the record was written");
        assert_eq!(read(&record_of(&root, NAME)), recorded(TEXT.as_bytes()));
        assert_eq!(
            install(&root, NAME, OTHER),
            Done::Written,
            "now it is envai's"
        );
    }

    #[test]
    fn a_file_somebody_wrote_is_theirs() {
        let (_dir, root) = world();
        fs::create_dir_all(root.join(NAME)).unwrap();
        fs::write(file(&root), "mine").unwrap();
        assert_eq!(install(&root, NAME, TEXT), Done::Kept(Why::Theirs));
        assert_eq!(read(&file(&root)), "mine");
        assert!(!record_of(&root, NAME).exists());
        assert_eq!(remove(&root, NAME), Done::Kept(Why::Theirs));
        assert_eq!(read(&file(&root)), "mine");
    }

    #[test]
    fn a_file_edited_since_envai_wrote_it_is_kept() {
        let (_dir, root) = world();
        ours(&root, TEXT);
        fs::write(file(&root), "edited").unwrap();
        assert_eq!(install(&root, NAME, OTHER), Done::Kept(Why::Edited));
        assert_eq!(install(&root, NAME, TEXT), Done::Kept(Why::Edited));
        assert_eq!(remove(&root, NAME), Done::Kept(Why::Edited));
        assert_eq!(read(&file(&root)), "edited");
        assert!(record_of(&root, NAME).exists());
    }

    #[test]
    fn a_root_that_is_a_file_fails_and_leaves_it_as_it_is() {
        let (_dir, root) = world();
        fs::write(&root, "not a folder").unwrap();
        assert!(matches!(install(&root, NAME, TEXT), Done::Failed(_)));
        assert_eq!(read(&root), "not a folder");
    }

    #[test]
    fn a_file_that_cannot_be_read_fails() {
        let (_dir, root) = world();
        fs::create_dir_all(file(&root)).unwrap();
        assert!(matches!(install(&root, NAME, TEXT), Done::Failed(_)));
        assert!(matches!(remove(&root, NAME), Done::Failed(_)));
        assert!(matches!(state(&root, NAME, TEXT), State::Kept));
    }

    #[test]
    fn a_file_that_changed_since_it_was_judged_is_not_written_over() {
        let (_dir, root) = world();
        ours(&root, TEXT);
        let changed = |done: Done| matches!(done, Done::Failed(why) if why.contains("changed"));
        assert!(changed(put(&root, NAME, OTHER, Some(b"what it was"))));
        assert!(changed(put(&root, NAME, OTHER, None)), "one appeared");
        assert_eq!(read(&file(&root)), TEXT);
    }

    #[test]
    fn a_name_that_could_leave_the_root_is_refused() {
        let (dir, root) = world();
        for bad in ["", "..", "a/b", "../x", "a\\b", "x..y"] {
            assert!(
                matches!(install(&root, bad, TEXT), Done::Failed(_)),
                "{bad:?}"
            );
            assert!(matches!(remove(&root, bad), Done::Failed(_)), "{bad:?}");
        }
        assert!(!root.exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn removing_takes_the_file_the_record_and_the_empty_folder_only() {
        let (_dir, root) = world();
        ours(&root, TEXT);
        assert_eq!(remove(&root, NAME), Done::Removed);
        assert!(!root.join(NAME).exists());
        assert!(root.exists(), "the root is never removed");
    }

    #[test]
    fn removing_leaves_what_a_person_kept_beside_the_skill() {
        let (_dir, root) = world();
        ours(&root, TEXT);
        fs::write(root.join(NAME).join("notes.md"), "mine").unwrap();
        assert_eq!(remove(&root, NAME), Done::Removed);
        assert!(!file(&root).exists() && !record_of(&root, NAME).exists());
        assert_eq!(read(&root.join(NAME).join("notes.md")), "mine");
    }

    #[test]
    fn removing_what_is_not_there_is_absent() {
        let (_dir, root) = world();
        assert_eq!(remove(&root, NAME), Done::Absent);
        assert!(!root.exists(), "nothing is made");
    }

    #[test]
    fn a_record_whose_file_was_deleted_is_cleared() {
        let (_dir, root) = world();
        ours(&root, TEXT);
        fs::remove_file(file(&root)).unwrap();
        assert_eq!(remove(&root, NAME), Done::Absent);
        assert!(!root.join(NAME).exists());
    }

    #[test]
    fn an_update_cut_short_before_its_record_is_taken_up_again() {
        let (_dir, root) = world();
        ours(&root, TEXT);
        fs::write(file(&root), OTHER).unwrap();
        assert_eq!(state(&root, NAME, OTHER), State::Current);
        assert_eq!(install(&root, NAME, OTHER), Done::Current);
        assert_eq!(remove(&root, NAME), Done::Removed);
    }

    #[test]
    fn an_empty_folder_envai_put_nothing_in_stays() {
        let (_dir, root) = world();
        fs::create_dir_all(root.join(NAME)).unwrap();
        assert_eq!(remove(&root, NAME), Done::Absent);
        assert!(root.join(NAME).is_dir());
    }

    #[test]
    fn the_list_tells_current_older_missing_and_kept_apart() {
        let (dir, root) = world();
        assert_eq!(state(&root, NAME, TEXT), State::Missing);
        ours(&root, TEXT);
        assert_eq!(state(&root, NAME, TEXT), State::Current);
        assert_eq!(state(&root, NAME, OTHER), State::Older);
        fs::write(file(&root), "edited").unwrap();
        assert_eq!(state(&root, NAME, TEXT), State::Kept, "edited");

        let theirs = dir.path().join("theirs");
        fs::create_dir_all(theirs.join(NAME)).unwrap();
        fs::write(file(&theirs), "mine").unwrap();
        assert_eq!(state(&theirs, NAME, TEXT), State::Kept, "somebody's");
        fs::write(file(&theirs), TEXT).unwrap();
        assert_eq!(state(&theirs, NAME, TEXT), State::Current, "adoptable");

        let real = dir.path().join("shared");
        fs::create_dir_all(&real).unwrap();
        let link = dir.path().join("link");
        symlink(&real, &link).unwrap();
        assert_eq!(state(&link, NAME, TEXT), State::Kept, "linked");
    }

    fn good() -> Vec<u8> {
        TEXT.as_bytes().to_vec()
    }

    #[test]
    fn a_program_that_prints_a_skill_gives_one() {
        assert_eq!(checked(NAME, &good()).as_deref(), Some(TEXT));
    }

    #[test]
    fn what_is_not_text_is_no_skill() {
        let mut bytes = good();
        bytes.extend_from_slice(&[0xff, 0xfe]);
        assert_eq!(checked(NAME, &bytes), None);
    }

    #[test]
    fn what_is_too_big_is_no_skill() {
        let mut bytes = good();
        bytes.resize(MOST_BYTES + 1, b'x');
        assert_eq!(checked(NAME, &bytes), None);
        bytes.truncate(MOST_BYTES);
        assert!(checked(NAME, &bytes).is_some(), "the cap itself is allowed");
    }

    #[test]
    fn what_has_no_front_matter_is_no_skill() {
        for text in [
            "name: demo\nbody\n",
            "\n---\nname: demo\n---\n",
            "---\nname: demo\nbody without a closing line\n",
            "",
        ] {
            assert_eq!(checked(NAME, text.as_bytes()), None, "{text:?}");
        }
    }

    #[test]
    fn what_names_another_skill_is_no_skill() {
        for text in [
            "---\nname: other\n---\nbody\n",
            "---\nname: demonstration\n---\n",
            "---\nname:demo\n---\n",
            "---\ndescription: name: demo\n---\n",
        ] {
            assert_eq!(checked(NAME, text.as_bytes()), None, "{text:?}");
        }
    }

    #[test]
    fn a_name_only_outside_the_front_matter_is_no_skill() {
        assert_eq!(
            checked(NAME, b"---\ndescription: x\n---\nname: demo\n"),
            None
        );
    }

    #[test]
    fn a_copy_that_changed_since_it_was_judged_is_not_removed() {
        let (_dir, root) = world();
        ours(&root, TEXT);
        let done = take_out(&root, NAME, b"what it was");
        assert!(matches!(done, Done::Failed(why) if why.contains("changed")));
        assert_eq!(read(&file(&root)), TEXT);
        assert!(record_of(&root, NAME).exists());
    }

    /// A folder envai may not write in: nothing is left half done.
    fn read_only(path: &Path) -> bool {
        fs::set_permissions(path, fs::Permissions::from_mode(0o555)).unwrap();
        // Whoever may write there all the same (root) proves nothing here.
        fs::write(path.join(".probe"), "").is_err()
    }

    #[test]
    fn a_root_envai_cannot_write_in_fails_and_makes_nothing() {
        let (_dir, root) = world();
        fs::create_dir_all(&root).unwrap();
        if !read_only(&root) {
            return;
        }
        assert!(matches!(install(&root, NAME, TEXT), Done::Failed(_)));
        assert_eq!(fs::read_dir(&root).unwrap().count(), 0);
        fs::set_permissions(&root, fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[test]
    fn a_folder_envai_cannot_write_in_keeps_the_file_it_had() {
        let (_dir, root) = world();
        ours(&root, TEXT);
        let dir = root.join(NAME);
        if !read_only(&dir) {
            return;
        }
        assert!(matches!(install(&root, NAME, OTHER), Done::Failed(_)));
        assert_eq!(read(&file(&root)), TEXT, "the file is still whole");
        assert_eq!(read(&record_of(&root, NAME)), recorded(TEXT.as_bytes()));
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 2, "no temp file left");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
    }
}
