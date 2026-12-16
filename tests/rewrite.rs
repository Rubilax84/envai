//! A settings file a person keeps is changed in place, never lost: what
//! cannot be read, or changed meanwhile, is left alone, and its permissions
//! and links stay as they were.

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};

use envai::core::fsutil::{read_or_empty, rewrite};

fn mode(path: &std::path::Path) -> u32 {
    fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn a_new_file_is_private_and_its_folder_is_made() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("deep/settings.json");
    assert!(rewrite(&file, |before| Ok(format!("{before}{{}}"))).unwrap());
    assert_eq!(fs::read_to_string(&file).unwrap(), "{}");
    assert_eq!(mode(&file), 0o600);
}

#[test]
fn an_existing_file_keeps_its_permissions() {
    let dir = tempfile::tempdir().unwrap();
    for kept in [0o644, 0o664, 0o600] {
        let file = dir.path().join(format!("s{kept:o}.json"));
        fs::write(&file, "{}").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(kept)).unwrap();
        rewrite(&file, |_| Ok("{\"a\": 1}".into())).unwrap();
        assert_eq!(mode(&file), kept, "{kept:o}");
        assert_eq!(fs::read_to_string(&file).unwrap(), "{\"a\": 1}");
    }
}

#[test]
fn a_file_that_cannot_be_read_is_not_written_over() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    fs::write(&file, "{\"mine\": true}").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o200)).unwrap();
    let mut asked = false;
    let error = rewrite(&file, |_| {
        asked = true;
        Ok("{}".into())
    })
    .unwrap_err();
    assert!(!asked);
    assert!(format!("{error:#}").contains("cannot read"), "{error:#}");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"mine\": true}");
    assert!(read_or_empty(&dir.path().join("none")).unwrap().is_empty());
}

#[test]
fn an_unchanged_file_is_not_written() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    fs::write(&file, "{}").unwrap();
    let before = fs::metadata(&file).unwrap();
    assert!(!rewrite(&file, |text| Ok(text.to_owned())).unwrap());
    let after = fs::metadata(&file).unwrap();
    use std::os::unix::fs::MetadataExt;
    assert_eq!(before.ino(), after.ino(), "not replaced");
}

#[test]
fn a_link_stays_a_link_and_its_target_changes() {
    let dir = tempfile::tempdir().unwrap();
    let kept = dir.path().join("dotfiles/settings.json");
    fs::create_dir_all(kept.parent().unwrap()).unwrap();
    fs::write(&kept, "{}").unwrap();
    let link = dir.path().join("settings.json");
    symlink(&kept, &link).unwrap();
    rewrite(&link, |_| Ok("{\"a\": 1}".into())).unwrap();
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert_eq!(fs::read_to_string(&kept).unwrap(), "{\"a\": 1}");
}

#[test]
fn a_file_changed_meanwhile_or_a_change_that_fails_leaves_it_alone() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("settings.json");
    fs::write(&file, "{}").unwrap();
    let error = rewrite(&file, |_| {
        fs::write(&file, "{\"agent\": 1}").unwrap();
        Ok("{\"envai\": 1}".into())
    })
    .unwrap_err();
    assert!(error.to_string().contains("changed while"), "{error}");
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"agent\": 1}");
    assert!(rewrite(&file, |_| anyhow::bail!("no")).is_err());
    assert_eq!(fs::read_to_string(&file).unwrap(), "{\"agent\": 1}");
    let left: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(left.len(), 1, "no temporary file left");
}

#[test]
fn a_link_to_nothing_is_refused_not_replaced_by_a_file() {
    let dir = tempfile::tempdir().unwrap();
    let link = dir.path().join("settings.json");
    let gone = dir.path().join("dotfiles/settings.json");
    symlink(&gone, &link).unwrap();
    let error = rewrite(&link, |_| Ok("{\"a\": 1}".into())).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("links to a file that is not there"),
        "{error}"
    );
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(!gone.exists());
    // Nothing to change: nothing to refuse either.
    assert!(!rewrite(&link, |before| Ok(before.to_owned())).unwrap());
    assert!(
        fs::symlink_metadata(&link)
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let left: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(left.len(), 1, "no temporary file left");
}
