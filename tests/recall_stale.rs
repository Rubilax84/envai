//! A recall run deletes the caches an older mask made before it reads any:
//! term bags and passage vectors built under `MASK_VERSION` - 1 may hold a
//! secret the current mask hides. Fixtures are synthetic.
mod support;

use std::fs;
use std::process::{Command, Stdio};

use envai::core::recall::mask::MASK_VERSION;
use support::*;

#[test]
fn a_search_deletes_what_an_older_mask_cached_and_keeps_the_current() {
    let world = World::new();
    let app = world.root();
    world.write(".claude/.keep", "");
    let cache = world.paths.recall_cache_dir();
    let old = MASK_VERSION - 1;
    let older_bag = cache.join(format!("v2-m{old}-0123abcd.erc"));
    let unmarked_bag = cache.join("v2-0123abcd.erc");
    let current_bag = cache.join(format!("v2-m{MASK_VERSION}-0123abcd.erc"));
    fs::create_dir_all(&cache).unwrap();
    for bag in [&older_bag, &unmarked_bag, &current_bag] {
        fs::write(bag, "bag").unwrap();
    }

    let out = Command::new(env!("CARGO_BIN_EXE_envai"))
        .args(["recall", "any", "words"])
        .current_dir(&app)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &world.home)
        .stdin(Stdio::null())
        .output()
        .unwrap();

    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(!older_bag.exists(), "an older mask's bag stays: {stderr}");
    assert!(
        !unmarked_bag.exists(),
        "a bag from before mask versions stays"
    );
    assert!(current_bag.exists(), "the current mask's bag is gone");
    let mark = fs::read_to_string(cache.join("mask-version")).unwrap();
    assert_eq!(mark.trim(), MASK_VERSION.to_string());
}
