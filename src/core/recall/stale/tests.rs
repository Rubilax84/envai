use std::os::unix::fs::symlink;
use std::path::PathBuf;

use super::*;
use crate::core::recall::cache::Cache;
use crate::core::recall::model::MODEL_ID;

struct Place {
    _root: tempfile::TempDir,
    paths: Paths,
    vectors: PathBuf,
}

fn place() -> Place {
    let root = tempfile::tempdir().unwrap();
    let paths = Paths::new(&root.path().join("home"), Some(&root.path().join("envai")));
    let vectors = paths.profiles_dir().join("work").join(VECTORS_DIR);
    fs::create_dir_all(&vectors).unwrap();
    fs::create_dir_all(paths.recall_cache_dir()).unwrap();
    Place {
        _root: root,
        paths,
        vectors,
    }
}

fn vector_dir(place: &Place, name: &str) -> PathBuf {
    let dir = place.vectors.join(name);
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("v2-key.evc"), "vectors").unwrap();
    dir
}

fn fake_model(models_dir: &Path, id: &str) {
    let dir = models_dir.join(id);
    fs::create_dir_all(dir.join("model.mlpackage")).unwrap();
    fs::write(dir.join("tokenizer.json"), "{}").unwrap();
}

#[test]
fn a_new_mask_version_deletes_older_term_bags_and_vectors_once() {
    let place = place();
    let cache_dir = place.paths.recall_cache_dir();
    let current_bags = Cache::new(cache_dir.clone()).file_for(Path::new("/w/s.jsonl"));
    fs::write(&current_bags, "bags").unwrap();
    let old_bags = cache_dir.join("v2-0123abcd.erc");
    fs::write(&old_bags, "bags with a leak").unwrap();
    let other = cache_dir.join("codex-cwds.json");
    fs::write(&other, "{}").unwrap();
    let retired_books: Vec<_> = RETIRED_BOOKS.iter().map(|it| cache_dir.join(it)).collect();
    for book in &retired_books {
        fs::write(book, "{}").unwrap();
    }
    let old = vector_dir(&place, &format!("{MODEL_ID}-m{}", MASK_VERSION - 1));
    let current = vector_dir(&place, &format!("{MODEL_ID}-m{MASK_VERSION}"));
    let odd = vector_dir(&place, "no-version-here");
    let summary = cache_dir.join(HANDOFF_DIR).join("s.txt");
    fs::create_dir_all(summary.parent().unwrap()).unwrap();
    fs::write(&summary, "a summary with a leak").unwrap();
    let pool = cache_dir
        .join(AFTER_COMPACTION_DIR)
        .join("s")
        .join("texts.jsonl");
    fs::create_dir_all(pool.parent().unwrap()).unwrap();
    fs::write(&pool, "a pool with a leak").unwrap();
    let copy = cache_dir.join(EARLIER_DIR).join("a1").join("s.md");
    fs::create_dir_all(copy.parent().unwrap()).unwrap();
    fs::write(&copy, "a copy with a leak").unwrap();

    forget_older_masks(&place.paths).unwrap();
    assert!(!cache_dir.join(EARLIER_DIR).exists(), "copies for walls");
    assert!(!cache_dir.join(AFTER_COMPACTION_DIR).exists(), "kept pools");
    assert!(!old_bags.exists() && !old.exists() && !odd.exists());
    assert!(!summary.parent().unwrap().exists(), "waiting summaries");
    let kept: Vec<_> = retired_books.iter().filter(|it| it.exists()).collect();
    assert!(kept.is_empty(), "older books of folders: {kept:?}");
    assert!(current_bags.exists() && other.exists() && current.exists());
    let mark = fs::read_to_string(cache_dir.join(SWEPT)).unwrap();
    assert_eq!(mark, MASK_VERSION.to_string());

    fs::write(&old_bags, "written after the sweep").unwrap();
    forget_older_masks(&place.paths).unwrap();
    assert!(old_bags.exists(), "swept once per mask version");

    fs::write(cache_dir.join(SWEPT), "1").unwrap();
    forget_older_masks(&place.paths).unwrap();
    assert!(!old_bags.exists(), "a mark of another version sweeps again");
}

#[test]
fn a_newer_masks_caches_stay_when_the_newer_envai_sweeps_the_older() {
    let place = place();
    let cache_dir = place.paths.recall_cache_dir();
    let newer_bags = cache_dir.join(format!("v2-m{}-0123abcd.erc", MASK_VERSION + 1));
    fs::write(&newer_bags, "bags").unwrap();
    let older_bags = cache_dir.join(format!("v2-m{}-0123abcd.erc", MASK_VERSION - 1));
    fs::write(&older_bags, "bags").unwrap();
    let newer = vector_dir(&place, &format!("{MODEL_ID}-m{}", MASK_VERSION + 1));
    fs::write(cache_dir.join(SWEPT), "garbage").unwrap();

    forget_older_masks(&place.paths).unwrap();
    assert!(
        newer_bags.exists() && newer.exists(),
        "a newer mask's caches stay"
    );
    assert!(!older_bags.exists(), "an unreadable mark sweeps");
}

#[test]
fn an_older_envai_after_a_newer_one_sweeps_nothing_and_keeps_the_mark() {
    let place = place();
    let cache_dir = place.paths.recall_cache_dir();
    let newer_mark = (MASK_VERSION + 1).to_string();
    fs::write(cache_dir.join(SWEPT), &newer_mark).unwrap();
    let own_old_bags = cache_dir.join(format!("v2-m{}-0123abcd.erc", MASK_VERSION - 1));
    fs::write(&own_old_bags, "bags").unwrap();
    let old = vector_dir(&place, &format!("{MODEL_ID}-m{}", MASK_VERSION - 1));

    forget_older_masks(&place.paths).unwrap();
    assert!(
        own_old_bags.exists() && old.exists(),
        "a newer mark: no sweep"
    );
    let mark = fs::read_to_string(cache_dir.join(SWEPT)).unwrap();
    assert_eq!(mark, newer_mark, "the mark is never lowered");
}

#[test]
fn nothing_to_sweep_is_no_error_and_links_are_removed_not_followed() {
    let empty = tempfile::tempdir().unwrap();
    let paths = Paths::new(
        &empty.path().join("home"),
        Some(&empty.path().join("envai")),
    );
    forget_older_masks(&paths).unwrap();
    assert!(paths.recall_cache_dir().join(SWEPT).exists());

    let place = place();
    let elsewhere = tempfile::tempdir().unwrap();
    let kept = elsewhere.path().join("keep.evc");
    fs::write(&kept, "not ours").unwrap();
    let link = place.vectors.join(format!("{MODEL_ID}-m1"));
    symlink(elsewhere.path(), &link).unwrap();
    let linked_profile = place.paths.profiles_dir().join("linked");
    symlink(elsewhere.path(), &linked_profile).unwrap();
    fs::create_dir_all(elsewhere.path().join(VECTORS_DIR).join("x-m1")).unwrap();

    forget_older_masks(&place.paths).unwrap();
    assert!(fs::symlink_metadata(&link).is_err(), "the link is gone");
    assert!(kept.exists(), "what it pointed to stays");
    assert!(
        elsewhere.path().join(VECTORS_DIR).join("x-m1").exists(),
        "a linked profile folder is not entered"
    );
}

#[test]
fn a_pruned_tuned_models_vectors_go_and_the_others_stay() {
    let place = place();
    let models = place.paths.models_dir();
    fake_model(&models, "tuned-aa");
    let kept = vector_dir(&place, &format!("tuned-aa-m{MASK_VERSION}"));
    let pruned = vector_dir(&place, &format!("tuned-bb-m{MASK_VERSION}"));
    let pruned_old = vector_dir(&place, "tuned-bb-m1");
    let base = vector_dir(&place, &format!("{MODEL_ID}-m{MASK_VERSION}"));

    forget_pruned_models(&place.paths, &models).unwrap();
    assert!(
        kept.exists() && base.exists(),
        "a held model and the base stay"
    );
    assert!(!pruned.exists() && !pruned_old.exists());
}
