//! `envai recall --tune` and `--untune` from the command line: the flags'
//! rules and the refusals before anything is downloaded or read.
mod support;

use std::path::Path;
use std::process::{Command, Output, Stdio};

use support::World;

fn run_envai(world: &World, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_envai"))
        .args(args)
        .current_dir(world.root())
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", world.home.to_str().unwrap())
        .env("SHELL", "/bin/zsh")
        .stdin(Stdio::null())
        .output()
        .unwrap()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn help_names_tune_and_untune() {
    let world = World::new();
    let out = run_envai(&world, &["recall", "--help"]);
    let help = String::from_utf8_lossy(&out.stdout);
    assert!(
        help.contains("--tune") && help.contains("--untune"),
        "{help}"
    );
}

#[test]
fn yes_belongs_to_tune_and_tune_stands_alone() {
    let world = World::new();
    let out = run_envai(&world, &["recall", "--yes"]);
    assert!(!out.status.success());
    assert!(stderr(&out).contains("--tune"), "{}", stderr(&out));
    for other in [["--tune", "--untune"], ["--tune", "--get-model"]] {
        let out = run_envai(&world, &["recall", other[0], other[1]]);
        assert!(!out.status.success(), "{other:?}");
        assert!(
            stderr(&out).contains("cannot be used with"),
            "{}",
            stderr(&out)
        );
    }
}

#[test]
fn untune_with_no_switch_made_changes_nothing() {
    let world = World::new();
    let out = run_envai(&world, &["recall", "--untune"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("nothing to switch back to"),
        "{}",
        stderr(&out)
    );
}

#[cfg(target_os = "macos")]
#[test]
fn tune_without_the_downloaded_model_asks_for_it_first() {
    let world = World::new();
    let out = run_envai(&world, &["recall", "--tune", "--yes"]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("--get-model first"),
        "{}",
        stderr(&out)
    );
    assert!(
        !tune_dir(&world.paths.cache_dir).exists(),
        "nothing was made"
    );
}

#[cfg(not(target_os = "macos"))]
#[test]
fn tune_runs_on_macos_only() {
    let world = World::new();
    let out = run_envai(&world, &["recall", "--tune", "--yes"]);
    assert!(stderr(&out).contains("macOS only"), "{}", stderr(&out));
}

#[test]
fn a_refused_tune_and_an_untune_delete_what_a_killed_run_left() {
    use envai::core::recall::mask::MASK_VERSION;
    for args in [&["recall", "--tune", "--yes"][..], &["recall", "--untune"]] {
        let world = World::new();
        let tune = tune_dir(&world.paths.cache_dir);
        let left = ["tmp", "pairs", "out"].map(|name| tune.join(name));
        for dir in &left {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join("train.jsonl"), "masked pairs").unwrap();
        }
        let vectors = world.paths.profiles_dir().join("abc/recall-vectors");
        let pruned = vectors.join(format!("tuned-bb-m{MASK_VERSION}"));
        std::fs::create_dir_all(&pruned).unwrap();
        let out = run_envai(&world, args);
        assert!(!out.status.success(), "{args:?} is refused");
        assert!(left.iter().all(|dir| !dir.exists()), "{args:?}");
        assert!(!pruned.exists(), "{args:?}: a pruned model's vectors");
        assert!(tune.exists(), "the tune folder itself stays");
    }
}

fn tune_dir(cache: &Path) -> std::path::PathBuf {
    cache.join(envai::core::recall::tune::TUNE_DIR)
}
