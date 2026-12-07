use std::fs;
use std::process::Command;

use envai::core::os::Os;
use envai::core::upgrade::asset;

const PIPELINE: &str = include_str!("../.gitlab-ci.yml");

fn publish() -> (&'static str, &'static str) {
    let job = PIPELINE.split("\npublish:\n").nth(1).unwrap();
    job.split_once("\n  release:\n").unwrap()
}

/// What stands under `release:` becomes part of a shell line, where a tag's
/// own words would be run.
#[test]
fn the_text_of_a_tag_is_never_put_into_a_shell_line() {
    let (_, release) = publish();
    assert!(release.contains("\n    description: release-note.md\n"));
    for variable in ["CI_COMMIT_TAG_MESSAGE", "CI_COMMIT_MESSAGE"] {
        assert!(!release.contains(variable), "{variable}");
    }
}

#[test]
fn a_note_is_published_as_it_was_written() {
    let (job, _) = publish();
    let line = job
        .lines()
        .find_map(|line| line.strip_prefix("    - "))
        .unwrap();
    let folder = tempfile::tempdir().unwrap();
    let note = "Hides `env` and $(touch ran) and \"$HOME\".\n\n- 'one' %s \\n";
    assert!(
        Command::new("sh")
            .args(["-c", line])
            .env("CI_COMMIT_TAG_MESSAGE", note)
            .current_dir(folder.path())
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(
        fs::read_to_string(folder.path().join("release-note.md")).unwrap(),
        format!("{note}\n")
    );
    assert!(!folder.path().join("ran").exists());
}

/// What envai upgrades from and install.sh installs is what a release
/// builds, checks, uploads and links, file by file.
#[test]
fn every_file_a_computer_takes_is_built_and_published() {
    let built = include_str!("../scripts/build-release.sh");
    let installer = include_str!("../install.sh");
    let mac_upload = include_str!("../scripts/publish-macos.sh");
    let upload = PIPELINE.split("\nupload:\n").nth(1).unwrap();
    let upload = upload.split("\npublish:\n").next().unwrap();
    let words = |line: &str| -> Vec<String> {
        let line = upload
            .lines()
            .find(|l| l.trim_start().starts_with(line))
            .unwrap();
        line.split_whitespace().map(String::from).collect()
    };
    let (_, release) = publish();
    for (os, arch) in [
        (Os::Mac, "aarch64"),
        (Os::Mac, "x86_64"),
        (Os::Linux, "x86_64"),
        (Os::Linux, "aarch64"),
    ] {
        let file = asset(os, arch).unwrap();
        let named = format!("\"$NAME-{}\"", file.strip_prefix("envai-").unwrap());
        assert!(installer.contains(&named), "{file}");
        let sum = format!("{file}.sha256");
        if os == Os::Mac {
            // Built and uploaded on a Mac: it links Core ML, which GitLab's
            // Linux runner lacks.
            assert!(built.contains("-output \"$OUT/$NAME-macos\""), "{file}");
            assert!(
                mac_upload.contains(&format!("for each in {file} {sum}")),
                "{file}"
            );
            assert_linked(release, file, &sum);
            continue;
        }
        let builds = |line: &str| line.trim_start().starts_with("build ") && line.ends_with(&named);
        assert!(built.lines().any(builds), "{file}");
        assert!(words("- cd target/dist").contains(&sum), "{file}");
        assert!(
            words("for file in")
                .iter()
                .any(|word| word.trim_end_matches(';') == file),
            "{file}"
        );
        assert_linked(release, file, &sum);
    }
}

/// The release links a file and its checksum to the package they are uploaded to.
fn assert_linked(release: &str, file: &str, sum: &str) {
    for each in [file, sum] {
        let link = format!(
            "- name: {each}\n          url: $PACKAGE/{each}\n          filepath: /{each}\n"
        );
        assert!(release.contains(&link), "{each}");
    }
}
