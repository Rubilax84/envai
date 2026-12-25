//! What each step refuses.

use crate::world::{PROGRAMS, World, ok, refused};
use serde_json::json;

#[test]
fn what_is_not_ready_is_told_before_anything_is_built() {
    let says = |spoil: &str, why: &str| {
        let world = World::new();
        world.sh(spoil);
        refused(&world.release(&[]), why);
        assert_eq!(world.lines("cargo"), ["audit"], "{why}: only its presence");
    };
    let push = "git commit -qam x && git push -q origin main";
    let live = |spoil: &str, why: &str| {
        let world = World::new();
        world.sh(&format!("{spoil} && {push}"));
        let head = world.sh("git rev-parse HEAD");
        let args = ["1.2.3", "../note", "--live-checked", head.trim()];
        refused(&world.run("release.sh", &args, &[]), why);
    };
    says("touch new", "commit first");
    says("echo >>README.md", "commit first");
    says("echo ' ' >../note", "the note is empty");
    says("echo 'a `b`' >../note", "a backtick or a dollar sign");
    says("echo 'a $B' >../note", "a backtick or a dollar sign");
    says("echo 'in /Users/me' >../note", "a path of this computer");
    says("echo 'from me@example.com' >../note", "or an address");
    live(
        "echo 'version = \"1.2.4\"' >Cargo.toml",
        "not the version in Cargo.toml",
    );
    live(
        "sed -i.o s/1.2.3/1.2.2/ Cargo.lock && rm *.o",
        "Cargo.lock has another version",
    );
    live("echo '## 1.2.2' >CHANGELOG.md", "CHANGELOG.md does not say");
    live("echo >README.md", "README.md does not say");
    live(
        "sed -i.o s/1.2.3/1.2.2/ scripts/formula.sh && rm scripts/*.o",
        "scripts/formula.sh does not say",
    );
    live(
        "echo two >crates/envai-embed/src/lib.rs",
        "crates/envai-embed changed since v1.2.2",
    );
    let world = World::new();
    world.sh("git commit -q --allow-empty -m unpushed");
    let args = ["1.2.3", "../note"];
    refused(
        &world.run("release/ready.sh", &args, &[]),
        "push this commit to main first",
    );
    let world = World::new();
    refused(
        &world.run("release/ready.sh", &["1.2", "../note"], &[]),
        "'1.2' is not a version",
    );
    refused(
        &world.run("release/ready.sh", &args, &[("NO_GH", "1")]),
        "gh is not signed in",
    );
    refused(
        &world.run("release/ready.sh", &args, &[("NO_KEY", "1")]),
        "does not sign",
    );
    refused(
        &world.run("release/ready.sh", &args, &[("CARGO_FAILS", "audit")]),
        "cargo-audit is not installed",
    );
    world.sh("rm ../bin/glab && ln -s /nowhere ../bin/glab");
    let path = format!("{}:/usr/bin:/bin", world.at("bin").display());
    refused(
        &world.run("release/ready.sh", &args, &[("PATH", &path)]),
        "is not installed",
    );
}

#[test]
fn a_changed_envai_embed_with_a_new_version_is_ready() {
    let world = World::new();
    world.sh("echo two >crates/envai-embed/src/lib.rs
         echo 'version = \"0.1.2\"' >crates/envai-embed/Cargo.toml
         git commit -qam x && git push -q origin main");
    ok(&world.run("release/ready.sh", &["1.2.3", "../note"], &[]));
}

/// The build of main is believed since only maintainers push it.
#[test]
fn what_others_may_push_is_not_released() {
    let open = [
        json!([{"access_level": 30}]),
        json!([{"access_level": 40}, {"access_level": null, "user_id": 7}]),
        json!([]),
    ];
    let closed = json!([{"access_level": 40}]);
    for levels in open {
        for (file, holds, why) in [
            (
                "branch",
                json!({"push_access_levels": levels, "merge_access_levels": closed}),
                "change main",
            ),
            (
                "branch",
                json!({"push_access_levels": closed, "merge_access_levels": levels}),
                "change main",
            ),
            (
                "tags",
                json!([{"name": "v*", "create_access_levels": levels}]),
                "push a tag v*",
            ),
            (
                "tags",
                json!([{"name": "w*", "create_access_levels": closed}]),
                "push a tag v*",
            ),
        ] {
            let world = World::new();
            world.write(&format!("gitlab/{file}"), &holds.to_string());
            refused(
                &world.run("release/ready.sh", &["1.2.3", "../note"], &[]),
                why,
            );
        }
    }
}

#[test]
fn main_is_waited_for_and_has_to_be_green() {
    let world = World::new();
    let run = || world.run("release/main-green.sh", &[&world.commit], &[]);
    world.pipelines(&["created", "running", "success"]);
    ok(&run());
    for status in ["failed", "canceled", "skipped"] {
        world.pipelines(&["running", status]);
        refused(&run(), status);
    }
    // No pipeline yet, and an answer that is none.
    let green = format!(
        "[]\nnot json\n[{{\"status\": \"success\", \"sha\": \"{}\"}}]\n",
        world.commit
    );
    world.write("gitlab/pipelines", &green);
    ok(&run());
    world.write("gitlab/pipelines", "[]\n");
    refused(&run(), "did not finish");
}

#[test]
fn only_what_main_built_at_this_commit_is_taken() {
    let world = World::new();
    let into = world.at("into");
    std::fs::create_dir(&into).unwrap();
    let into = into.display().to_string();
    let run = || world.run("release/ci-built.sh", &[&world.commit, &into], &[]);
    let none = "no whole green pipeline of main";
    ok(&run());
    // A tag may bear the name main, at this very commit.
    for (key, value) in [
        ("tag", json!(true)),
        ("tag", json!(null)),
        ("ref", json!("other")),
        ("status", json!("failed")),
        ("commit", json!({"id": "0".repeat(40)})),
        ("name", json!("other")),
    ] {
        for job in 0..3 {
            world.jobs(|jobs| jobs[job][key] = value.clone());
            refused(&run(), none);
        }
    }
    world.jobs(|_| {});
    let whole = world.read("gitlab/pipelines");
    for (from, to) in [
        ("\"push\"", "\"merge_request_event\""),
        ("\"main\"", "\"refs/merge-requests/1/head\""),
        ("success", "running"),
        (world.commit.as_str(), "0000"),
    ] {
        world.write("gitlab/pipelines", &whole.replace(from, to));
        refused(&run(), none);
    }
    world.write("gitlab/pipelines", "[]\n");
    refused(&run(), none);
    world.write("gitlab/pipelines", &whole);
    world.write("gitlab/built/envai-linux-arm64", "another");
    refused(&run(), "envai-linux-arm64 is not what its checksum says");
}

#[test]
fn the_mac_program_is_kept_once_everything_passed() {
    let world = World::new();
    let folder = world.at("into");
    std::fs::create_dir(&folder).unwrap();
    let into = folder.display().to_string();
    let run = |with: &[(&str, &str)]| world.run("release/mac.sh", &["1.2.3", &into], with);
    let all = ["audit", "clippy", "test", "build"];
    for (at, step) in all[..3].iter().enumerate() {
        std::fs::remove_file(world.at("cargo")).ok();
        assert!(!run(&[("CARGO_FAILS", step)]).status.success(), "{step}");
        assert_eq!(world.lines("cargo"), all[..=at]);
    }
    refused(&run(&[("BUILDS", "1.2.2")]), "another version than 1.2.3");
    refused(
        &run(&[("CARGO_EDITS", "test")]),
        "the checkout changed meanwhile",
    );
    world.sh("git checkout -q README.md");
    assert!(!folder.join("envai-macos").exists());
    ok(&run(&[]));
    std::fs::remove_file(world.at("cargo")).unwrap();
    ok(&run(&[]));
    assert_eq!(world.lines("cargo"), [""; 0], "made before");
    // Neither a changed program nor one of another commit is taken for it.
    world.write("into/envai-macos", "another");
    ok(&run(&[]));
    assert_eq!(world.lines("cargo"), all);
    world.sh("git commit -q --allow-empty -m two");
    ok(&run(&[]));
    assert_eq!(world.lines("cargo").len(), 8);
}

#[test]
fn a_tag_that_is_another_one_is_left() {
    let run = |world: &World| world.run("release/tag.sh", &["v1.2.3", "../note"], &[]);
    let world = World::new();
    world.sh("git tag -a v1.2.3 -m another");
    refused(&run(&world), "v1.2.3 has another note");
    assert_eq!(world.sh("git ls-remote origin refs/tags/v1.2.3"), "");
    let world = World::new();
    world.sh(
        "git tag -a v1.2.3 -F ../note HEAD~1 && git push -q origin v1.2.3 && git tag -d v1.2.3",
    );
    refused(&run(&world), "v1.2.3 names another commit");
    let world = World::new();
    world.sh("git tag -a v1.2.3 -F ../note && git push -q origin v1.2.3");
    world.sh("git tag -d v1.2.3 && git tag -a v1.2.3 -F ../note HEAD~1");
    refused(&run(&world), "is not the one on GitLab");
    // Made here, but the push did not get through.
    let world = World::new();
    world.sh("git tag -a v1.2.3 --cleanup=verbatim -F ../note");
    ok(&run(&world));
    assert!(!world.sh("git ls-remote origin refs/tags/v1.2.3").is_empty());
}

#[test]
fn a_file_that_arrives_spoilt_is_told() {
    let world = World::new();
    let kept = world.built();
    let args = ["v1.2.3", &kept, "envai-macos"];
    let done = world.run("release/upload.sh", &args, &[("SPOILS", "envai-macos")]);
    refused(&done, "envai-macos did not arrive as it is");
}

/// The package registry takes a file from every developer.
#[test]
fn nothing_is_signed_when_gitlab_holds_another_file() {
    for program in PROGRAMS {
        for file in [program.to_owned(), format!("{program}.sha256")] {
            let world = World::new();
            let kept = world.built();
            for each in PROGRAMS {
                ok(&world.run(
                    "release/upload.sh",
                    &["v1.2.3", &kept, each, &format!("{each}.sha256")],
                    &[],
                ));
            }
            world.write(&format!("gitlab/package/{file}"), "another");
            let why = format!("another {file} of v1.2.3");
            refused(&world.run("release/sign.sh", &["v1.2.3", &kept], &[]), &why);
            refused(
                &world.run("release/upload.sh", &["v1.2.3", &kept, &file], &[]),
                &why,
            );
            assert_eq!(world.lines("signed"), [""; 0], "{file}");
        }
    }
}

#[test]
fn a_program_changed_here_is_not_signed_and_a_bad_signature_is_made_anew() {
    let world = World::new();
    let kept = world.built();
    for each in PROGRAMS {
        ok(&world.run(
            "release/upload.sh",
            &["v1.2.3", &kept, each, &format!("{each}.sha256")],
            &[],
        ));
    }
    let asc = format!("{}/envai-macos.sha256.asc", world.kept());
    world.write(&asc, "of something else\n");
    ok(&world.run("release/sign.sh", &["v1.2.3", &kept], &[]));
    assert_eq!(world.lines("signed").len(), 3);
    // By another key.
    let other = world.read(&asc).replace("4ACE", "0000");
    world.write(&asc, &other);
    ok(&world.run("release/sign.sh", &["v1.2.3", &kept], &[]));
    assert_eq!(world.lines("signed").len(), 4);
    world.write(&format!("{}/envai-macos", world.kept()), "another");
    refused(
        &world.run("release/sign.sh", &["v1.2.3", &kept], &[]),
        "not what its checksum says",
    );
}

/// The words of a note are run nowhere, and every file has its address.
#[test]
fn a_note_is_published_as_it_was_written() {
    let world = World::new();
    let note = "Hides `env` and $(touch ran) and \"$HOME\".\n\n- 'one' %s \\n\n";
    world.write("note", note);
    let run = || world.run("release/gitlab-release.sh", &["v1.2.3", "../note"], &[]);
    ok(&run());
    let release: serde_json::Value = serde_json::from_str(&world.read("gitlab/release")).unwrap();
    assert_eq!(release["description"], note);
    assert_eq!(release["tag_name"], "v1.2.3");
    assert!(!world.at("repo/ran").exists());
    let links = release["assets"]["links"].as_array().unwrap();
    assert_eq!(links.len(), 9);
    for program in PROGRAMS {
        for end in ["", ".sha256", ".sha256.asc"] {
            let file = format!("{program}{end}");
            let at = "https://gitlab.com/api/v4/projects/1/packages/generic/envai/v1.2.3";
            let link = json!({"name": file, "url": format!("{at}/{file}"),
                "direct_asset_path": format!("/{file}"), "link_type": "package"});
            assert!(links.contains(&link), "{file}");
        }
    }
    ok(&run());
    assert_eq!(world.lines("writes"), ["release"], "made once");
    world.write("note", "Another.\n");
    refused(&run(), "GitLab has another release v1.2.3");
}

#[test]
fn the_release_page_has_to_give_what_was_built() {
    let world = World::new();
    ok(&world.release(&[]));
    let kept = world.at(&world.kept()).display().to_string();
    ok(&world.run("release/public.sh", &["v1.2.3", &kept], &[]));
    world.write("gitlab/package/envai-linux-x64.sha256.asc", "another");
    let done = world.run("release/public.sh", &["v1.2.3", &kept], &[]);
    refused(
        &done,
        "the release page gives another envai-linux-x64.sha256.asc",
    );
}

/// An answer that is neither yes nor no publishes nothing.
#[test]
fn crates_io_is_asked_what_it_has() {
    let world = World::new();
    let run = |with: &[(&str, &str)]| world.run("release/crates.sh", &[], with);
    refused(
        &run(&[("CRATES_IO", "503")]),
        "crates.io answered 503 about envai-embed 0.1.1",
    );
    assert_eq!(world.lines("writes"), [""; 0]);
    world.write("crates/envai-embed-0.1.1", "");
    ok(&run(&[]));
    assert_eq!(world.lines("writes"), ["crate envai"]);
}

#[test]
fn the_formula_names_what_was_built_here_and_never_goes_back() {
    let world = World::new();
    let kept = world.built();
    let run = || world.run("release/homebrew.sh", &["1.2.3", &kept], &[]);
    // Someone else's work on main meanwhile stays; the registry is not asked.
    world.write("gitlab/package/envai-macos.sha256", &"f".repeat(64));
    world.sh("git commit -q --allow-empty -m later && git push -q origin main && git reset -q --hard HEAD~1");
    ok(&run());
    let log = world.sh("git -C ../origin.git log --format=%s -2 main");
    assert_eq!(log, "chore: the Homebrew formula of 1.2.3\nlater\n");
    let sum = world.read(&format!("{}/envai-macos.sha256", world.kept()));
    let formula = world.sh("git -C ../origin.git show main:Formula/envai.rb");
    assert!(formula.contains(&sum[..64]));
    assert_eq!(world.sh("git worktree list | wc -l").trim(), "1");
    world.write(&format!("{}/envai-macos", world.kept()), "another");
    refused(&run(), "not what its checksum says");
    for newer in ["1.2.10", "1.10.0", "2.0.0"] {
        let world = World::new();
        let kept = world.built();
        world.sh(&format!(
            "scripts/formula.sh {newer} {} >Formula/envai.rb && git commit -qam x && git push -q origin main",
            "0".repeat(64)
        ));
        let done = world.run("release/homebrew.sh", &["1.2.3", &kept], &[]);
        refused(&done, &format!("the formula is at {newer} already"));
    }
}

#[test]
fn a_mirror_that_stays_behind_is_told() {
    let world = World::new();
    let kept = world.built();
    world.write("bin/gh", "#!/bin/sh\necho old\n");
    let done = world.run("release/homebrew.sh", &["1.2.3", &kept], &[]);
    refused(&done, "GitHub's mirror did not get the formula");
}
