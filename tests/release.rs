use std::fs;
use std::process::Command;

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
