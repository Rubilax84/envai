//! The skills `envai codeglance on` puts into a profile and `off` takes out
//! again, run as a person runs it. `upgrade` is only reached from the
//! dashboard, whose installer is cargo or Homebrew: what it does with the
//! skill is held by the unit tests of `commands::skills` instead.

mod support;

use std::fs;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::PathBuf;

use envai::core::skill::{self, Done};
use support::cli::*;

const ON: &str = "[mcp_servers.codeglance]\ncommand = \"x\"\n";
const SKILLS: [&str; 2] = ["envai", "codeglance"];

/// A codeglance that has no `skill` command, as an older one has not.
const OLDER_CODEGLANCE: &str =
    "#!/bin/sh\ncase \"$*\" in\n  skill) echo 'unknown command' >&2; exit 2 ;;\nesac\n";
/// One that prints what is no skill.
const JUNK_CODEGLANCE: &str = "#!/bin/sh\ncase \"$*\" in\n  skill) echo '# not a skill' ;;\nesac\n";
/// One that prints a skill of another name.
const OTHER_NAME_CODEGLANCE: &str =
    "#!/bin/sh\ncase \"$*\" in\n  skill) printf -- '---\\nname: other\\n---\\n' ;;\nesac\n";
/// One that prints a skill and then fails.
const FAILING_CODEGLANCE: &str = "#!/bin/sh\ncase \"$*\" in\n  skill) printf -- '---\\nname: codeglance\\n---\\n'; exit 1 ;;\nesac\n";
/// One that prints a skill and then more than a skill may be.
const BIG_CODEGLANCE: &str = "#!/bin/sh\ncase \"$*\" in\n  skill) printf -- '---\\nname: codeglance\\n---\\n'; head -c 262144 /dev/zero | tr '\\0' x ;;\nesac\n";
/// One that writes down each time it is asked for its skill.
const COUNTING_CODEGLANCE: &str = "#!/bin/sh\ncase \"$*\" in\n  skill) echo asked >> \"$HOME/asked\"; printf -- '---\\nname: codeglance\\n---\\nbody\\n' ;;\nesac\n";

impl Cli {
    /// What `args` printed, without its closing line break.
    fn said(&self, args: &[&str]) -> String {
        self.ok(args).trim_end().to_owned()
    }

    fn at(&self, path: &str) -> PathBuf {
        self.world.home.join(path)
    }

    /// Both skills and both records are in the skills folder `dir`, as
    /// `on` writes them.
    fn has_both(&self, dir: &str) {
        let skill = |name: &str| self.file(&format!("{dir}/{name}/SKILL.md"));
        assert_eq!(skill("envai"), ENVAI_SKILL);
        assert_eq!(skill("codeglance"), FAKE_SKILL);
        for name in SKILLS {
            let record = self.file(&format!("{dir}/{name}/.envai-installed"));
            assert_eq!(record.trim().len(), 64, "{name}: a SHA-256 in hex");
        }
    }

    /// Neither skill is there; the skills folder itself may be.
    fn has_neither(&self, dir: &str) {
        for name in SKILLS {
            assert!(!self.at(&format!("{dir}/{name}")).exists(), "{dir}/{name}");
        }
    }
}

#[test]
fn a_claude_profile_gets_both_skills_and_loses_them_leaving_its_folder_as_it_was() {
    let cli = Cli::new();
    cli.installed();
    cli.world.write(".claude/skills/mine/SKILL.md", "mine");
    let on = cli.said(&["on", "main"]);
    assert_eq!(
        on,
        "codeglance is on for main: from its next start, and its tools no longer ask"
    );
    cli.has_both(".claude/skills");
    assert_eq!(cli.file(".claude/skills/mine/SKILL.md"), "mine");
    let inode = |path: &str| fs::metadata(cli.at(path)).unwrap().ino();
    let before = inode(".claude/skills/envai/SKILL.md");
    cli.ok(&["on", "main"]);
    assert_eq!(
        inode(".claude/skills/envai/SKILL.md"),
        before,
        "the same text is not written again"
    );
    let off = cli.said(&["off", "main"]);
    assert_eq!(off, "codeglance is off for main, and its tools ask again");
    cli.has_neither(".claude/skills");
    assert_eq!(cli.file(".claude/skills/mine/SKILL.md"), "mine");
    let again = cli.said(&["off", "main"]);
    assert_eq!(again, "codeglance is off for main", "nothing left to say");
}

#[test]
fn a_codex_profile_gets_both_skills_and_loses_them() {
    let cli = Cli::new();
    cli.installed();
    cli.ok(&["on", "codex-work"]);
    cli.has_both(".codex-work/skills");
    cli.ok(&["off", "codex-work"]);
    cli.has_neither(".codex-work/skills");
    assert!(cli.at(".codex-work/skills").is_dir(), "the folder stays");
}

#[test]
fn off_for_a_profile_that_never_had_them_makes_no_folder() {
    let cli = Cli::new();
    cli.installed();
    cli.ok(&["off", "codex-work"]);
    assert!(!cli.at(".codex-work/skills").exists());
}

#[test]
fn antigravity_gets_them_in_the_one_folder_for_every_profile() {
    let cli = Cli::new();
    cli.installed();
    cli.ok(&["on", "antigravity"]);
    cli.has_both(".gemini/config/skills");
    assert!(!cli.at(".gemini/antigravity-cli/skills").exists());
    cli.ok(&["off", "antigravity"]);
    cli.has_neither(".gemini/config/skills");
}

#[test]
fn profiles_that_share_a_skills_folder_keep_the_skills_while_one_has_codeglance() {
    let cli = Cli::new();
    cli.installed();
    cli.world.write(".codex/config.toml", ON);
    cli.ok(&["on", "codex"]);
    cli.world.write(".codex-work/config.toml", ON);
    cli.ok(&["on", "codex-work"]);
    cli.ok(&["off", "codex-work"]);
    cli.has_neither(".codex-work/skills");
    cli.has_both(".codex/skills");
    cli.ok(&["on", "codex-work"]);
    cli.world.write(".codex-work/config.toml", ON);
    fs::remove_dir_all(cli.at(".codex-work/skills")).unwrap();
    symlink(cli.at(".codex/skills"), cli.at(".codex-work/skills")).unwrap();
    let off = cli.said(&["off", "codex-work"]);
    assert_eq!(
        off, "codeglance is off for codex-work",
        "the folder is another profile's too: nothing is judged, nothing said"
    );
    cli.has_both(".codex/skills");
    cli.world.write(".codex-work/config.toml", "");
    cli.ok(&["off", "codex"]);
    cli.has_neither(".codex/skills");
}

#[test]
fn a_codeglance_without_the_skill_command_still_gives_the_profile_the_rest() {
    let cli = Cli::new();
    cli.installed_as(OLDER_CODEGLANCE);
    let on = cli.said(&["on", "codex-work"]);
    assert!(
        on.ends_with(
            ". codeglance gave no skill (an older one has none), so only envai's was installed"
        ),
        "{on}"
    );
    assert_eq!(cli.file(".codex-work/skills/envai/SKILL.md"), ENVAI_SKILL);
    assert!(!cli.at(".codex-work/skills/codeglance").exists());
    assert!(
        cli.file(".codex-work/hooks.json")
            .contains("codeglance hook")
    );
    cli.ok(&["off", "codex-work"]);
    cli.has_neither(".codex-work/skills");
}

#[test]
fn what_a_program_prints_that_is_no_skill_is_not_installed() {
    for script in [
        JUNK_CODEGLANCE,
        OTHER_NAME_CODEGLANCE,
        FAILING_CODEGLANCE,
        BIG_CODEGLANCE,
    ] {
        let cli = Cli::new();
        cli.installed_as(script);
        let on = cli.said(&["on", "codex-work"]);
        assert!(on.contains("codeglance gave no skill"), "{script}: {on}");
        assert!(
            !cli.at(".codex-work/skills/codeglance").exists(),
            "{script}"
        );
        assert!(cli.at(".codex-work/skills/envai/SKILL.md").exists());
    }
}

#[test]
fn a_skill_somebody_edited_or_wrote_survives_on_and_off_and_is_said() {
    let cli = Cli::new();
    cli.installed();
    cli.ok(&["on", "codex-work"]);
    let edited = cli.at(".codex-work/skills/envai/SKILL.md");
    fs::write(&edited, "my own words").unwrap();
    let theirs = cli
        .world
        .write(".codex-work/skills/codeglance/SKILL.md", "theirs");
    fs::remove_file(cli.at(".codex-work/skills/codeglance/.envai-installed")).unwrap();
    for state in ["on", "off"] {
        let said = cli.ok(&[state, "codex-work"]);
        assert!(
            said.contains(
                ". ~/.codex-work/skills/envai/SKILL.md was changed by hand, so it was left as it is"
            ),
            "{state}: {said}"
        );
        assert!(
            said.contains(
                ". ~/.codex-work/skills/codeglance/SKILL.md is not envai's, so it was left as it is"
            ),
            "{state}: {said}"
        );
        assert_eq!(fs::read_to_string(&edited).unwrap(), "my own words");
        assert_eq!(fs::read_to_string(&theirs).unwrap(), "theirs");
    }
}

#[test]
fn a_skill_folder_that_is_a_link_is_left_alone_and_said() {
    let cli = Cli::new();
    cli.installed();
    let real = cli.world.write("shared/codeglance/SKILL.md", "shared");
    fs::create_dir_all(cli.at(".codex-work/skills")).unwrap();
    symlink(
        cli.at("shared/codeglance"),
        cli.at(".codex-work/skills/codeglance"),
    )
    .unwrap();
    for state in ["on", "off"] {
        let said = cli.ok(&[state, "codex-work"]);
        assert!(
            said.contains(". ~/.codex-work/skills/codeglance is a link, so it was left as it is"),
            "{state}: {said}"
        );
        assert_eq!(fs::read_to_string(&real).unwrap(), "shared");
        assert_eq!(
            fs::read_dir(cli.at("shared/codeglance")).unwrap().count(),
            1,
            "{state}: nothing written through the link"
        );
    }
    let said = cli.ok(&["on", "codex-work"]);
    assert!(said.contains("is a link"));
    assert_eq!(cli.file(".codex-work/skills/envai/SKILL.md"), ENVAI_SKILL);
}

#[test]
fn a_skills_folder_envai_cannot_use_stops_nothing_and_is_said() {
    let cli = Cli::new();
    cli.installed();
    cli.world
        .write(".codex-work/skills", "a file, not a folder");
    let on = cli.said(&["on", "codex-work"]);
    assert!(
        on.contains("~/.codex-work/skills/envai/SKILL.md was left as it is: "),
        "{on}"
    );
    assert!(
        on.contains("~/.codex-work/skills/codeglance/SKILL.md was left as it is: "),
        "{on}"
    );
    assert_eq!(cli.file(".codex-work/skills"), "a file, not a folder");
    assert!(
        cli.file(".codex-work/hooks.json")
            .contains("codeglance hook"),
        "the hook is written all the same"
    );
}

#[test]
fn the_list_names_a_profile_whose_skills_are_older_or_missing() {
    let cli = Cli::new();
    cli.installed();
    let line = |cli: &Cli| {
        cli.ok(&[])
            .lines()
            .find(|line| line.starts_with("  codex-work  "))
            .unwrap()
            .to_owned()
    };
    cli.world.write(".codex-work/config.toml", ON);
    cli.instructed(".codex-work/AGENTS.md");
    let hint = "; skills older or missing: envai codeglance on codex-work";
    let missing = line(&cli);
    assert!(missing.ends_with(hint), "none of them there: {missing}");

    let root = cli.at(".codex-work/skills");
    cli.skilled(".codex-work/skills");
    let hooked = line(&cli);
    assert!(!hooked.contains("skills"), "both current: {hooked}");

    let older = "---\nname: codeglance\n---\nan older text\n";
    assert_eq!(skill::install(&root, "codeglance", older), Done::Written);
    assert!(line(&cli).ends_with(hint), "codeglance's is older");
    cli.skilled(".codex-work/skills");
    assert!(!line(&cli).contains("skills"));

    fs::remove_dir_all(root.join("envai")).unwrap();
    assert!(line(&cli).ends_with(hint), "envai's is missing");
    cli.skilled(".codex-work/skills");

    fs::write(root.join("envai/SKILL.md"), "edited").unwrap();
    fs::write(root.join("codeglance/SKILL.md"), "edited too").unwrap();
    assert!(
        !line(&cli).contains("skills"),
        "a skill somebody edited is not spoken of: {}",
        line(&cli)
    );
}

#[test]
fn the_list_judges_only_envais_skill_when_codeglance_gives_none() {
    let cli = Cli::new();
    cli.installed_as(OLDER_CODEGLANCE);
    cli.world.write(".codex-work/config.toml", ON);
    cli.instructed(".codex-work/AGENTS.md");
    let root = cli.at(".codex-work/skills");
    assert_eq!(skill::install(&root, "envai", ENVAI_SKILL), Done::Written);
    let listed = cli.ok(&[]);
    assert!(!listed.contains("skills older"), "{listed}");
    fs::remove_dir_all(root.join("envai")).unwrap();
    let listed = cli.ok(&[]);
    assert!(listed.contains("; skills older or missing"), "{listed}");
}

#[test]
fn the_list_asks_a_profile_that_is_off_nothing_about_skills() {
    let cli = Cli::new();
    cli.installed();
    let listed = cli.ok(&[]);
    assert!(!listed.contains("skills"), "{listed}");
}

#[test]
fn codeglance_is_asked_for_its_skill_once_a_command_and_once_a_list() {
    let cli = Cli::new();
    cli.installed_as(COUNTING_CODEGLANCE);
    let asked = || cli.file("asked").lines().count();
    cli.ok(&[]);
    assert_eq!(asked(), 0, "no profile has codeglance to judge it against");
    cli.ok(&["on", "codex-work"]);
    assert_eq!(asked(), 1);
    cli.world.write(".codex/config.toml", ON);
    cli.world.write(".codex-work/config.toml", ON);
    cli.ok(&[]);
    assert_eq!(asked(), 2, "two profiles on, one question");
}
