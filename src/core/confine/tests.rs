use std::fs;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};

use super::{around, opened};
use crate::core::config::NestConfig;
use crate::core::nest::Nest;

/// `shut` holding `a`, `own/inside` and `b`, by its real name.
fn shut() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let shut = dir.path().canonicalize().unwrap().join("shut");
    for folder in ["a", "own/inside", "own/beside", "b"] {
        fs::create_dir_all(shut.join(folder)).unwrap();
    }
    (dir, shut)
}

#[test]
fn a_shut_place_without_a_folder_claude_works_in_is_shut_whole() {
    let (_dir, shut) = shut();
    let elsewhere = Path::new("/w/app");
    assert_eq!(around(&shut, &[elsewhere]), std::slice::from_ref(&shut));
    let missing = shut.join("missing");
    assert_eq!(around(&missing, &[elsewhere]), [missing]);
}

#[test]
fn a_shut_place_holding_a_folder_claude_works_in_shuts_what_is_beside_it() {
    let (_dir, shut) = shut();
    let own = shut.join("own/inside");
    let beside = ["a", "b", "own/beside"].map(|folder| shut.join(folder));
    assert_eq!(around(&shut, &[&own]), beside);
    assert_eq!(around(&own, &[&own]), Vec::<PathBuf>::new());
}

#[test]
fn a_shut_place_is_judged_by_its_real_name() {
    let (dir, shut) = shut();
    let alias = dir.path().join("alias");
    symlink(&shut, &alias).unwrap();
    let own = shut.join("own/inside");
    let beside = ["a", "b", "own/beside"].map(|folder| shut.join(folder));
    assert_eq!(around(&alias, &[&own]), beside);
}

#[test]
fn a_socket_opens_the_sandbox_whether_or_not_sites_are_named() {
    let dir = tempfile::tempdir().unwrap();
    let nest = Nest::at(&dir.path().canonicalize().unwrap());
    let settings = nest.root().join(".claude/settings.json");
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let text = r#"{"sandbox": {"network": {
        "allowUnixSockets": ["/run/x"], "allowMachLookup": ["x"], "httpProxyPort": 1}}}"#;
    fs::write(settings, text).unwrap();
    let named = |allow_net| {
        let config = NestConfig {
            allow_net,
            ..NestConfig::default()
        };
        let opened = opened(&nest, &config, nest.root(), &[]);
        let key = |said: &String| said.rsplit('.').next().unwrap().to_owned();
        opened.iter().map(key).collect::<Vec<_>>()
    };
    // With any site within reach, a proxy opens none besides.
    assert_eq!(named(None), ["allowUnixSockets", "allowMachLookup"]);
    let with_sites = ["allowUnixSockets", "allowMachLookup", "httpProxyPort"];
    assert_eq!(named(Some(Vec::new())), with_sites);
}
