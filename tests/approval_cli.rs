//! `envai approval`, run as a person runs it, in a home of its own.

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use support::cli::*;

fn run(cli: &Cli, args: &[&str]) -> (bool, String) {
    let mut command = cli.envai(&[&["approval"], args].concat());
    said(&command.output().unwrap())
}

fn said_of(output: &std::process::Output) -> String {
    said(output).1
}

fn ok(cli: &Cli, args: &[&str]) -> String {
    let (good, said) = run(cli, args);
    assert!(good, "{args:?}: {said}");
    said
}

fn fails(cli: &Cli, args: &[&str]) -> String {
    let (good, said) = run(cli, args);
    assert!(!good, "{args:?}: {said}");
    said
}

const FILE: &str = ".codex-work/config.toml";
const LINE: &str = "approval_policy = \"on-request\"\n";

#[test]
fn the_list_shows_what_each_codex_file_says_and_names_the_agents_that_cannot() {
    let cli = Cli::new();
    let usual = ok(&cli, &[]);
    assert!(
        usual.contains("\n  codex-work  usual\n") || usual.starts_with("  codex-work  usual\n"),
        "{usual}"
    );
    assert!(
        usual.ends_with("Claude, Antigravity cannot be told this yet\n"),
        "{usual}"
    );
    assert_eq!(
        usual.matches("cannot be told").count(),
        1,
        "once, not per profile"
    );
    cli.world.write(FILE, LINE);
    assert!(ok(&cli, &[]).contains("  codex-work  ask\n"));
    cli.world.write(FILE, "approval_policy = \"never\"\n");
    assert!(ok(&cli, &[]).contains("  codex-work  never, set by hand\n"));
    cli.world.write(FILE, "approval_policy = \n");
    let unreadable = ok(&cli, &[]);
    assert!(
        unreadable.contains("  codex-work  unreadable, left alone: config.toml is not TOML"),
        "{unreadable}"
    );
}

#[test]
fn ask_writes_the_file_keeps_its_mode_and_a_second_run_changes_nothing() {
    let cli = Cli::new();
    let path = cli.world.home.join(FILE);
    cli.world.write(FILE, "model = \"m\"\n[a]\nb = 1\n");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
    let said = ok(&cli, &["ask", "codex-work"]);
    assert_eq!(
        said,
        "codex-work asks before it acts outside its sandbox: from its next start\n"
    );
    assert_eq!(cli.file(FILE), format!("model = \"m\"\n{LINE}[a]\nb = 1\n"));
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o7777;
    assert_eq!(mode, 0o640);
    let stamp = fs::metadata(&path).unwrap().modified().unwrap();
    std::thread::sleep(Duration::from_millis(20));
    let again = ok(&cli, &["ask", "codex-work"]);
    assert_eq!(again, "codex-work already asks: nothing changed\n");
    assert_eq!(
        fs::metadata(&path).unwrap().modified().unwrap(),
        stamp,
        "not rewritten"
    );
    assert!(ok(&cli, &[]).contains("  codex-work  ask\n"));
}

#[test]
fn usual_takes_the_line_out_and_says_so_when_it_has_none() {
    let cli = Cli::new();
    cli.world.write(FILE, &format!("a = 1\n{LINE}"));
    assert_eq!(
        ok(&cli, &["usual", "codex-work"]),
        "codex-work is back to its agent's own default: from its next start\n"
    );
    assert_eq!(cli.file(FILE), "a = 1\n");
    assert_eq!(
        ok(&cli, &["usual", "codex-work"]),
        "codex-work already has its agent's own default: nothing changed\n"
    );
}

#[test]
fn a_missing_file_is_made_with_only_the_line_and_privately_and_usual_makes_none() {
    let cli = Cli::new();
    fs::remove_file(cli.world.home.join(FILE)).unwrap();
    // Codex has left its login there: the folder is still a profile.
    cli.world.write(".codex-work/auth.json", "{}");
    ok(&cli, &["usual", "codex-work"]);
    assert!(
        !cli.world.home.join(FILE).exists(),
        "nothing to take out, nothing made"
    );
    ok(&cli, &["ask", "codex-work"]);
    assert_eq!(cli.file(FILE), LINE);
    let mode = fs::metadata(cli.world.home.join(FILE))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_profile_of_an_agent_without_it_is_an_error_naming_the_agent_and_nothing_is_written() {
    let cli = Cli::new();
    let before = cli.file(".gemini/antigravity-cli/settings.json");
    let said = fails(&cli, &["ask", "antigravity"]);
    assert!(
        said.contains("Antigravity cannot be told when to ask yet; only Codex can"),
        "{said}"
    );
    let claude = fails(&cli, &["ask", "main"]);
    assert!(
        claude.contains("Claude cannot be told when to ask yet; only Codex can"),
        "{claude}"
    );
    assert_eq!(cli.file(".gemini/antigravity-cli/settings.json"), before);
    assert!(
        !cli.world
            .home
            .join(".gemini/antigravity-cli/config.toml")
            .exists()
    );
}

#[test]
fn without_a_name_it_is_the_codex_profile_of_the_folder_never_claudes() {
    let cli = Cli::new();
    let said = fails(&cli, &["ask"]);
    assert!(
        said.contains("no Codex starts here: name the profile"),
        "{said}"
    );
    let used = cli.envai(&["use", "codex-work"]).output().unwrap();
    assert!(used.status.success(), "{}", said_of(&used));
    assert_eq!(
        ok(&cli, &["ask"]),
        "codex-work asks before it acts outside its sandbox: from its next start\n"
    );
    assert_eq!(cli.file(FILE), LINE);
}

#[test]
fn a_file_that_is_no_toml_is_an_error_and_is_left_as_it_is() {
    let cli = Cli::new();
    cli.world.write(FILE, "approval_policy = \n");
    let said = fails(&cli, &["ask", "codex-work"]);
    assert!(
        said.contains("config.toml is not TOML envai can read"),
        "{said}"
    );
    assert_eq!(cli.file(FILE), "approval_policy = \n");
}

#[test]
fn an_unknown_profile_or_word_is_refused() {
    let cli = Cli::new();
    assert!(fails(&cli, &["ask", "nobody"]).contains("there is no profile 'nobody'"));
    assert!(fails(&cli, &["never", "codex-work"]).contains("never"));
}

#[test]
fn usual_never_reports_a_default_when_a_root_policy_remains() {
    let cli = Cli::new();
    for text in [
        "\"approval_policy\" = \"on-request\"\n",
        "[approval_policy]\ngranular = true\n",
    ] {
        cli.world.write(FILE, text);
        let said = fails(&cli, &["usual", "codex-work"]);
        assert!(said.contains("approval_policy"), "{said}");
        assert_eq!(cli.file(FILE), text);
    }
}
