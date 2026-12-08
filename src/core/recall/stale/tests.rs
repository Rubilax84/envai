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
    let old = vector_dir(&place, &format!("{MODEL_ID}-m{}", MASK_VERSION - 1));
    let current = vector_dir(&place, &format!("{MODEL_ID}-m{MASK_VERSION}"));
    let odd = vector_dir(&place, "no-version-here");

    forget_older_masks(&place.paths).unwrap();
    assert!(!old_bags.exists() && !old.exists() && !odd.exists());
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
