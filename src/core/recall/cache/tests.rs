use std::os::unix::fs::PermissionsExt;

use super::*;
use crate::core::recall::bm25::WEIGHT_USER;

#[test]
fn round_trips_and_invalidates_on_stamp_or_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::new(dir.path().join("recall"));
    let path = Path::new("/tmp/fake/session.jsonl");
    let stamp = Stamp {
        length: 42,
        written: 1000,
    };
    let entries = vec![
        CachedEntry {
            number: 1,
            time: "2026-12-03 09:17".into(),
            kind: EntryKind::User,
            length: 16,
            bag: Bag::from_weighted(&[("deploy migration", WEIGHT_USER)]),
        },
        CachedEntry {
            number: 2,
            time: "2026-12-03 09:18".into(),
            kind: EntryKind::Tool("Bash".into()),
            length: 0,
            bag: Bag::default(),
        },
    ];
    assert_eq!(cache.load(path, stamp), None);
    cache.save(path, stamp, &entries);
    assert_eq!(cache.load(path, stamp), Some(entries));
    let grown = Stamp {
        length: 43,
        written: 1000,
    };
    let touched = Stamp {
        length: 42,
        written: 1001,
    };
    assert_eq!(cache.load(path, grown), None);
    assert_eq!(cache.load(path, touched), None);

    let dir_meta = fs::metadata(dir.path().join("recall")).unwrap();
    let file_meta = fs::metadata(cache.file_for(path)).unwrap();
    assert_eq!(dir_meta.permissions().mode() & 0o777, 0o700);
    assert_eq!(file_meta.permissions().mode() & 0o777, 0o600);

    let file = cache.file_for(path);
    let mut bytes = fs::read(&file).unwrap();
    bytes.pop();
    fs::write(&file, &bytes).unwrap();
    assert_eq!(cache.load(path, stamp), None);
}

#[test]
fn a_files_name_carries_the_mask_version_so_an_older_masks_is_never_read() {
    let cache = Cache::new(PathBuf::from("/c"));
    let file = cache.file_for(Path::new("/w/s.jsonl"));
    let name = file.file_name().unwrap().to_str().unwrap();
    assert!(
        name.starts_with(&format!("v{FORMAT_VERSION}-m{MASK_VERSION}-")),
        "{name}"
    );
    assert!(!is_outdated_file(name));
    assert!(is_outdated_file(&format!("v{FORMAT_VERSION}-0123.erc")));
    assert!(!is_outdated_file("codex-cwds-v1.json"));
}

#[test]
fn only_an_older_format_or_mask_is_outdated_so_a_newer_envais_files_stay() {
    let (format, mask) = (FORMAT_VERSION, MASK_VERSION);
    let named = |format: u32, mask: u32| format!("v{format}-m{mask}-0123abcd.erc");
    assert!(is_outdated_file(&named(format, mask - 1)), "older mask");
    assert!(is_outdated_file(&named(format - 1, mask)), "older format");
    assert!(!is_outdated_file(&named(format, mask + 1)), "newer mask");
    assert!(!is_outdated_file(&named(format + 1, mask)), "newer format");
    assert!(
        is_outdated_file(&named(format + 1, mask - 1)),
        "a newer format of an older mask"
    );
    assert!(is_outdated_file("vx-m3-0123abcd.erc"), "unreadable version");
    assert!(is_outdated_file("v2-mx-0123abcd.erc"), "unreadable mask");
    assert!(is_outdated_file("v2-m3.erc"), "no key after the mask");
    assert!(is_outdated_file("0123abcd.erc"), "no version at all");
}

#[test]
fn a_write_left_half_done_is_outdated_and_other_hidden_files_are_not() {
    let cache = Cache::new(PathBuf::from("/c/recall"));
    let current = cache.file_for(Path::new("/w/s.jsonl"));
    let leftover = crate::core::fsutil::temp_sibling(&current);
    let name = leftover.file_name().unwrap().to_str().unwrap();
    assert!(is_outdated_file(name), "{name}");
    assert!(
        !is_outdated_file(".mask-version.123-456.tmp"),
        "not a cache"
    );
    assert!(
        !is_outdated_file(".notes.123-456.tmp"),
        "not of an erc file"
    );
    assert!(
        !is_outdated_file("v7-m7-0123.erc.123-456.tmp"),
        "not hidden"
    );
}

#[test]
fn from_entry_records_length_and_v1_cache_is_a_miss() {
    let dir = tempfile::tempdir().unwrap();
    let cache = Cache::new(dir.path().join("recall"));
    let path = Path::new("/tmp/fake/v1-session.jsonl");
    let stamp = Stamp {
        length: 42,
        written: 1000,
    };

    let raw = serde_json::json!({
        "type": "user",
        "timestamp": "2026-12-03T09:17:00Z",
        "message": { "content": "deploy migration now" }
    })
    .to_string();
    let entries = crate::core::recall::transcript::entries_from_str(&raw);
    let cached = CachedEntry::from_entry(&entries[0]);
    assert_eq!(cached.length, "deploy migration now".len() as u32);

    // A v1 cache file at the old filename is ignored by v2.
    let key = transcript_key(path);
    fsutil::private_dir(&dir.path().join("recall")).unwrap();
    let mut v1_bytes = Vec::new();
    v1_bytes.extend_from_slice(MAGIC);
    v1_bytes.extend_from_slice(&1u32.to_le_bytes());
    v1_bytes.extend_from_slice(&stamp.length.to_le_bytes());
    v1_bytes.extend_from_slice(&stamp.written.to_le_bytes());
    v1_bytes.extend_from_slice(&0u32.to_le_bytes());
    fs::write(
        dir.path().join("recall").join(format!("v1-{key}.erc")),
        &v1_bytes,
    )
    .unwrap();
    assert_eq!(cache.load(path, stamp), None);

    // Even if v1-versioned bytes sit at the v2 path, decode rejects the old version.
    fs::write(cache.file_for(path), &v1_bytes).unwrap();
    assert_eq!(cache.load(path, stamp), None);
}
