use envai::core::os::Os;
use envai::core::upgrade::asset;

const PIPELINE: &str = include_str!("../../.gitlab-ci.yml");
const SHARED: &str = include_str!("../../scripts/release/lib.sh");

/// What envai upgrades from and install.sh installs is what is built and
/// published, file by file.
#[test]
fn every_file_a_computer_takes_is_built_and_published() {
    let built = include_str!("../../scripts/build-release.sh");
    let installer = include_str!("../../install.sh");
    let programs = SHARED
        .lines()
        .find_map(|line| line.strip_prefix("PROGRAMS="))
        .unwrap();
    for (os, arch) in [
        (Os::Mac, "aarch64"),
        (Os::Mac, "x86_64"),
        (Os::Linux, "x86_64"),
        (Os::Linux, "aarch64"),
    ] {
        let file = asset(os, arch).unwrap();
        let named = format!("\"$NAME-{}\"", file.strip_prefix("envai-").unwrap());
        assert!(installer.contains(&named), "{file}");
        assert!(
            programs
                .trim_matches('"')
                .split(' ')
                .any(|each| each == file),
            "{file}"
        );
        // The Mac one is built on a Mac: it links Core ML, which GitLab's
        // Linux runner lacks.
        let builds = |line: &str| match os {
            Os::Mac => line.contains("-output \"$OUT/$NAME-macos\""),
            _ => line.trim_start().starts_with("build ") && line.ends_with(&named),
        };
        assert!(built.lines().any(builds), "{file}");
    }
}

/// A release takes the programs main built, so main builds every commit but
/// the formula's, by the very title it is given.
#[test]
fn main_builds_what_may_be_released() {
    let job = PIPELINE.split("\nbuild:\n").nth(1).unwrap();
    let rules = job.split("\n  script:\n").next().unwrap();
    let main = "$CI_COMMIT_BRANCH == $CI_DEFAULT_BRANCH";
    assert!(rules.contains(&format!("\n    - if: {main}\n")));
    let title = "chore: the Homebrew formula of ";
    let formula = format!("{main} && $CI_COMMIT_TITLE =~ /^{title}[0-9.]+$/'\n      when: never\n");
    assert!(rules.contains(&formula));
    let writes = include_str!("../../scripts/release/homebrew.sh");
    assert!(writes.contains(&format!("-m \"{title}$version\"")));
}

/// `ci-built.sh` asks for each of these by name.
#[test]
fn a_release_waits_for_every_job_there_is() {
    let asked = include_str!("../../scripts/release/ci-built.sh");
    for job in ["check", "minimum-rust", "build"] {
        assert!(PIPELINE.contains(&format!("\n{job}:\n")), "{job}");
        assert!(asked.contains(&format!("\"{job}\"")), "{job}");
    }
}

/// The tag names what main checked: nothing is run for it, its text least.
#[test]
fn a_release_tag_starts_nothing() {
    let rules = PIPELINE.split("\nworkflow:\n  rules:\n").nth(1).unwrap();
    let first = "    - if: $CI_COMMIT_TAG =~ /^v\\d+\\.\\d+\\.\\d+$/\n      when: never\n";
    assert!(rules.starts_with(first));
    assert!(!PIPELINE.contains("CI_COMMIT_TAG_MESSAGE"));
}
