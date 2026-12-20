//! `envai codeglance`, run as a person runs it, with agents that only write
//! down what they were told.

mod support;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use envai::core::codeglance;
use envai::core::codeglance::instructions;
use envai::core::registry::RegistryStore;
use serde_json::Value;
use support::cli::*;

#[test]
fn the_list_says_where_it_is_and_which_profiles_have_it() {
    let cli = Cli::new();
    let listed = cli.ok(&[]);
    assert!(
        listed.starts_with(
            "codeglance is not installed. Install it with: cargo install --locked codeglance"
        ),
        "{listed}"
    );
    assert!(listed.contains("\n  codex-work  off"), "{listed}");
    let program = cli.installed();
    cli.world.write(
        ".codex-work/config.toml",
        "[mcp_servers.codeglance]\ncommand = \"x\"\ndefault_tools_approval_mode = \"approve\"\n",
    );
    let listed = cli.ok(&[]);
    assert!(
        listed.contains("\n  codex-work  on; instructions missing: envai codeglance on codex-work"),
        "without envai's lines in AGENTS.md: {listed}"
    );
    cli.instructed(".codex-work/AGENTS.md");
    let listed = cli.ok(&[]);
    assert!(
        listed.contains("on; skills older or missing: envai codeglance on codex-work"),
        "{listed}"
    );
    cli.skilled(".codex-work/skills");
    let listed = cli.ok(&[]);
    let first = listed.lines().next().unwrap();
    assert_eq!(first, format!("codeglance {}", program.display()));
    let codex = listed.lines().filter(|line| line.ends_with("  on"));
    assert_eq!(codex.count(), 1, "{listed}");
    let hooks = envai::core::codeglance::hooks::CODEX
        .with("{}", &program.to_string_lossy())
        .unwrap();
    let file = cli.world.write(".codex-work/hooks.json", &hooks);
    let listed = cli.ok(&[]);
    assert!(
        listed.contains("\n  codex-work  on; Codex waits for your OK: type /hooks in Codex"),
        "{listed}"
    );
    let trusted: String = [
        "pre_tool_use",
        "session_start",
        "user_prompt_submit",
        "post_tool_use",
    ]
    .iter()
    .map(|event| {
        format!(
            "[hooks.state.\"{}:{event}:0:0\"]\ntrusted_hash = \"sha256:ab\"\n",
            file.display()
        )
    })
    .collect();
    cli.world.write(
        ".codex-work/config.toml",
        &format!("[mcp_servers.codeglance]\ncommand = \"x\"\ndefault_tools_approval_mode = \"approve\"\n{trusted}"),
    );
    let listed = cli.ok(&[]);
    assert!(
        listed.contains("\n  codex-work  on\n") || listed.ends_with("\n  codex-work  on"),
        "{listed}"
    );
}

#[test]
fn an_outside_agent_is_told_by_its_own_command_and_only_when_needed() {
    let cli = Cli::new();
    let home = cli.world.home.clone();
    let off = cli.ok(&["off", "codex-work"]);
    assert_eq!(
        off.trim(),
        "codeglance is off for codex-work",
        "off needs no program"
    );
    assert_eq!(
        cli.calls(&home),
        Vec::<String>::new(),
        "it had nothing to take away"
    );
    let refused = cli.fails(&["on", "codex-work"]);
    assert!(refused.contains("codeglance is not installed"), "{refused}");
    let installed = cli.installed();
    let program = installed
        .to_string_lossy()
        .replace(&*home.to_string_lossy(), "~");
    let on = cli.ok(&["on", "codex-work"]);
    assert_eq!(
        on.trim(),
        "codeglance is on for codex-work: from its next start. its tools were left as they \
         were: config.toml has no table [mcp_servers.codeglance] to put it in. Codex runs its \
         hook once you trust it: /hooks in Codex",
        "the table is the agent's to write; where it is not there, nothing is invented"
    );
    assert_eq!(
        cli.calls(&home),
        [format!(
            "codex|~/.codex-work|mcp add codeglance -- {program} serve"
        )]
    );
    let written = fs::read_to_string(home.join(".codex-work/hooks.json")).unwrap();
    let hooks: serde_json::Value = serde_json::from_str(&written).unwrap();
    let events: Vec<&String> = hooks["hooks"].as_object().unwrap().keys().collect();
    assert_eq!(
        events,
        [
            "PostToolUse",
            "PreToolUse",
            "SessionStart",
            "UserPromptSubmit"
        ],
        "Codex's events, no PostCompact: {written}"
    );
    assert_eq!(
        hooks["hooks"]["PreToolUse"][0]["matcher"],
        "Read|Bash|mcp__.*codeglance.*"
    );
    assert!(
        hooks["hooks"]["SessionStart"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with("codeglance hook"),
        "{written}"
    );
    assert!(
        !home.join(".codex-work/settings.json").exists(),
        "nothing of Claude's"
    );
    let started_by = |command: &str| {
        cli.world.write(
            ".codex-work/config.toml",
            &format!("[mcp_servers.codeglance]\ncommand = \"{command}\"\n"),
        );
    };
    started_by(&installed.to_string_lossy());
    let on = cli.ok(&["on", "codex-work"]);
    assert!(on.contains(", and its tools no longer ask"), "{on}");
    assert!(
        cli.file(".codex-work/config.toml")
            .contains("default_tools_approval_mode = \"approve\"\n"),
        "{}",
        cli.file(".codex-work/config.toml")
    );
    assert_eq!(cli.calls(&home), Vec::<String>::new(), "already on");
    let again = cli.ok(&["on", "codex-work"]);
    assert!(
        !again.contains("its tools"),
        "nothing to say twice: {again}"
    );
    started_by("/usr/local/old/codeglance");
    cli.ok(&["on", "codex-work"]);
    assert_eq!(
        cli.calls(&home),
        [
            "codex|~/.codex-work|mcp remove codeglance".to_owned(),
            format!("codex|~/.codex-work|mcp add codeglance -- {program} serve")
        ],
        "one that starts another program is moved to this one"
    );
    cli.world
        .write(".codex-work/config.toml", "[mcp_servers.codeglance]\n");
    fs::write(home.join("refuse"), "").unwrap();
    let refused = cli.fails(&["on", "codex-work"]);
    fs::remove_file(home.join("refuse")).unwrap();
    assert!(refused.contains("said: no, not now"), "{refused}");
    assert_eq!(
        cli.calls(&home),
        ["codex|~/.codex-work|mcp remove codeglance"],
        "nothing is added where the old one could not be taken out"
    );
    started_by(&installed.to_string_lossy());
    cli.ok(&["off", "codex-work"]);
    assert_eq!(
        cli.calls(&home),
        ["codex|~/.codex-work|mcp remove codeglance"]
    );
    let left = fs::read_to_string(home.join(".codex-work/hooks.json")).unwrap();
    assert!(
        !left.contains("codeglance"),
        "off takes the hook out: {left}"
    );

    cli.ok(&["on", "antigravity"]);
    assert_eq!(
        cli.calls(&home),
        [format!("agy||mcp add codeglance -- {program} serve")]
    );
    let antigravity = home.join(".gemini/antigravity-cli");
    assert!(
        !antigravity.join("hooks.json").exists(),
        "Antigravity has no hooks codeglance answers"
    );
    let settings: Value =
        serde_json::from_str(&fs::read_to_string(antigravity.join("settings.json")).unwrap())
            .unwrap();
    assert_eq!(
        settings["permissions"]["allow"],
        serde_json::json!([
            "mcp(codeglance/board)",
            "mcp(codeglance/claim)",
            "mcp(codeglance/find_symbol)"
        ]),
        "every tool codeglance lists, named one by one"
    );
    assert!(settings.get("hooks").is_none());
    let off = cli.ok(&["off", "antigravity"]);
    assert!(off.contains(", and its tools ask again"), "{off}");
    assert!(
        !cli.file(".gemini/antigravity-cli/settings.json")
            .contains("mcp("),
        "off takes the rules out"
    );
    cli.calls(&home);
    cli.world.write(".codex-work/config.toml", "");
    fs::remove_file(home.join("usual/codex")).unwrap();
    let lacking = cli.fails(&["on", "codex-work"]);
    assert!(
        lacking.contains("Codex is not installed. Install it with: npm install -g @openai/codex"),
        "{lacking}"
    );
    assert_eq!(cli.calls(&home), Vec::<String>::new());
    fs::write(home.join("refuse"), "").unwrap();
    let failed = cli.fails(&["on", "antigravity"]);
    assert!(failed.contains("said: no, not now"), "{failed}");
    assert!(
        !cli.file(".gemini/antigravity-cli/settings.json")
            .contains("hooks")
    );
}

#[test]
fn claude_gets_its_server_and_its_hook_and_loses_both() {
    let cli = Cli::new();
    let home = cli.world.home.clone();
    let program = cli.installed();
    let tilde = |text: &str| text.replace(&*home.to_string_lossy(), "~");
    let short = tilde(&program.to_string_lossy());

    let usual = cli.ok(&["on", "main"]);
    assert!(usual.contains("codeglance is on for main"), "{usual}");
    assert_eq!(
        cli.calls(&home),
        [format!(
            "claude||mcp add --scope user codeglance -- {short} serve"
        )],
        "the usual Claude, without a profile named"
    );
    let settings: Value = serde_json::from_str(&cli.file(".claude/settings.json")).unwrap();
    let hook = &settings["hooks"]["SessionStart"][0]["hooks"][0]["command"];
    assert_eq!(
        hook.as_str().unwrap(),
        guarded(&program.display().to_string())
    );

    let made = cli.made("work");
    let theirs = r#"{"model": "opus", "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "ding"}]}]}}"#;
    fs::write(made.join("settings.json"), theirs).unwrap();
    cli.ok(&["on", "work"]);
    let told = cli.calls(made.parent().unwrap());
    let added = format!("mcp add --scope user codeglance -- {short} serve");
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].starts_with("installed|") && told[0].ends_with(&added),
        "{told:?}"
    );
    let settings = fs::read_to_string(made.join("settings.json")).unwrap();
    assert!(
        settings.contains("codeglance hook") && settings.contains("\"ding\""),
        "{settings}"
    );
    assert!(settings.contains("\"model\": \"opus\""), "{settings}");
    assert!(settings.contains("\"mcp__codeglance\""), "{settings}");

    fs::write(
        made.join(".claude.json"),
        r#"{"mcpServers": {"codeglance": {}}}"#,
    )
    .unwrap();
    let off = cli.ok(&["off", "work"]);
    assert_eq!(
        off.trim(),
        "codeglance is off for work, and its tools ask again"
    );
    let told = cli.calls(made.parent().unwrap());
    assert!(
        told[0].ends_with(" mcp remove --scope user codeglance"),
        "{told:?}"
    );
    let settings = fs::read_to_string(made.join("settings.json")).unwrap();
    assert!(!settings.contains("codeglance"), "{settings}");
    assert!(settings.contains("\"ding\""), "{settings}");
}

#[test]
fn a_linked_settings_file_is_written_where_it_points() {
    let cli = Cli::new();
    cli.installed();
    let real = cli.world.write("dotfiles/claude.json", "{}");
    std::os::unix::fs::symlink(&real, cli.world.home.join(".claude/settings.json")).unwrap();
    cli.ok(&["on", "main"]);
    assert!(
        fs::read_to_string(&real)
            .unwrap()
            .contains("codeglance hook")
    );
    let link = cli.world.home.join(".claude/settings.json");
    assert!(
        link.symlink_metadata().unwrap().file_type().is_symlink(),
        "still a link"
    );
}

#[test]
fn settings_envai_cannot_write_leave_codeglance_wholly_off() {
    let cli = Cli::new();
    cli.installed();
    let settings = cli.world.home.join(".claude/settings.json");
    for broken in [r#"{"hooks": []}"#, r#"{"hooks": "#] {
        fs::write(&settings, broken).unwrap();
        let said = cli.fails(&["on", "main"]);
        assert!(said.contains("settings.json"), "{said}");
        assert!(cli.calls(&cli.world.home).is_empty(), "no server added");
        assert_eq!(fs::read_to_string(&settings).unwrap(), broken);
    }
    fs::remove_file(&settings).unwrap();
    std::os::unix::fs::symlink(cli.world.home.join("gone.json"), &settings).unwrap();
    let said = cli.fails(&["on", "main"]);
    assert!(said.contains("links to a file that is not there"), "{said}");
    assert!(cli.calls(&cli.world.home).is_empty(), "no server added");
    assert!(
        settings
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let off = cli.ok(&["off", "main"]);
    assert!(off.contains("codeglance is off for main"), "{off}");
    assert!(
        settings
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink()
    );
}

#[test]
fn a_confined_claude_is_allowed_the_server_while_it_has_it() {
    let cli = Cli::new();
    cli.installed();
    let made = cli.made("work");
    let store = RegistryStore::new(cli.world.paths.registry_file());
    let allowed = |names: Option<Vec<&str>>| {
        store
            .update(|registry| {
                let record = registry.profiles.get_mut(&made).unwrap();
                record.config.allow_mcp = names.map(|n| n.into_iter().map(Into::into).collect());
                Ok(())
            })
            .unwrap();
    };
    let names = || {
        let registry = store.load().unwrap();
        registry.profiles[&made].config.allow_mcp.clone()
    };
    fs::write(
        made.join(".claude.json"),
        r#"{"mcpServers": {"github": {}}}"#,
    )
    .unwrap();
    allowed(Some(vec!["github"]));
    // Instructions that cannot be read keep nothing else from being done.
    fs::create_dir_all(made.join("CLAUDE.md")).unwrap();
    let on = cli.ok(&["on", "work"]);
    assert!(
        on.contains("and the MCP servers it may take name it"),
        "{on}"
    );
    assert!(on.contains("CLAUDE.md was left as it is"), "{on}");
    fs::remove_dir(made.join("CLAUDE.md")).unwrap();
    assert_eq!(names(), Some(vec!["codeglance".into(), "github".into()]));
    let again = cli.ok(&["on", "work"]);
    assert!(!again.contains("may take"), "{again}");
    let off = cli.ok(&["off", "work"]);
    assert!(off.contains("no longer name it"), "{off}");
    assert_eq!(names(), Some(vec!["github".into()]));
    allowed(None);
    cli.ok(&["on", "work"]);
    assert_eq!(names(), None, "a Claude that takes any server is left so");
}

#[test]
fn a_managed_claude_without_its_own_install_is_not_mistaken_for_the_usual() {
    let cli = Cli::new();
    cli.installed();
    let made = cli.made("work");
    let store = RegistryStore::new(cli.world.paths.registry_file());
    store
        .update(|registry| {
            registry.profiles.get_mut(&made).unwrap().installed = None;
            Ok(())
        })
        .unwrap();
    let failed = cli.fails(&["on", "work"]);
    assert!(
        failed.contains("not installed into this folder"),
        "{failed}"
    );
    assert_eq!(
        cli.calls(&cli.world.home),
        Vec::<String>::new(),
        "the usual Claude untouched"
    );
}

#[test]
fn no_profile_named_means_the_one_that_starts_here() {
    let cli = Cli::new();
    cli.installed();
    let failed = cli.fails(&["on"]);
    assert!(
        failed.contains("nothing starts here: name the profile"),
        "{failed}"
    );
    let failed = cli.fails(&["on", "nobody"]);
    assert!(!failed.is_empty());
}

#[test]
fn the_board_is_what_codeglance_says_without_its_greeting() {
    let cli = Cli::new();
    let program = cli.installed();
    let repo = cli.world.root();
    let refused = codeglance::board(&program, &repo).unwrap_err().to_string();
    assert_eq!(refused, "not in a repository");
    fs::create_dir_all(repo.join(".git")).unwrap();
    assert_eq!(
        codeglance::board(&program, &repo).unwrap(),
        "Nothing new on the board."
    );
    let gone = codeglance::board(&cli.world.home.join("none"), &repo);
    assert!(
        gone.unwrap_err()
            .to_string()
            .contains("cannot ask codeglance")
    );
}

/// What an older envai wrote, with someone else's entry beside it.
const OLDER: &str = r#"{
  "hooks": {
    "PreToolUse": [
      {"matcher": "Read|Bash", "hooks": [{"type": "command", "command": "/old/codeglance hook"}]},
      {"matcher": "Bash", "hooks": [{"type": "command", "command": "guard.sh"}]}
    ]
  }
}"#;

/// The same, with the tools approved as `on` leaves them.
const OLDER_APPROVED: &str = r#"{
  "permissions": {"allow": ["mcp__codeglance"]},
  "hooks": {
    "PreToolUse": [
      {"matcher": "Read|Bash", "hooks": [{"type": "command", "command": "/old/codeglance hook"}]},
      {"matcher": "Bash", "hooks": [{"type": "command", "command": "guard.sh"}]}
    ]
  }
}"#;

/// The command envai writes: the guard, then the program.
fn guarded(program: &str) -> String {
    format!("command -v {program} >/dev/null 2>&1 || exit 0; exec {program} hook")
}

fn brought_up_to_date(settings: &str, program: &Path) {
    let read: Value = serde_json::from_str(settings).unwrap();
    let pre = read["hooks"]["PreToolUse"].as_array().unwrap();
    let ours = guarded(&program.display().to_string());
    let commands: Vec<&str> = pre
        .iter()
        .map(|group| group["hooks"][0]["command"].as_str().unwrap())
        .collect();
    assert_eq!(commands, ["guard.sh", ours.as_str()], "{settings}");
    assert_eq!(pre[0]["matcher"], "Bash");
    assert_eq!(
        pre[1]["matcher"],
        "Read|Bash|Edit|MultiEdit|Write|NotebookEdit|mcp__.*codeglance.*"
    );
}

/// The usual Claude, started through envai, finds codeglance's entries as
/// this envai writes them, the person's own beside them kept.
#[test]
fn the_usual_claude_starts_with_codeglances_entries_up_to_date() {
    let cli = Cli::new();
    let program = cli.installed();
    let settings = cli.world.write(".claude/settings.json", OLDER);
    let ran = cli.envai(&["run", "--profile", "main"]).output().unwrap();
    assert!(ran.status.success(), "{}", said(&ran).1);
    assert!(cli.file("calls").starts_with("claude||"), "it started");
    brought_up_to_date(&fs::read_to_string(&settings).unwrap(), &program);
}

/// A profile envai made, started through it, gets them the same way.
#[test]
fn a_made_profiles_claude_starts_with_codeglances_entries_up_to_date() {
    let cli = Cli::new();
    let program = cli.installed();
    let made = cli.made("work");
    fs::write(made.join("settings.json"), OLDER).unwrap();
    let ran = cli.envai(&["run", "--profile", "work"]).output().unwrap();
    assert!(ran.status.success(), "{}", said(&ran).1);
    assert_eq!(cli.calls(made.parent().unwrap()).len(), 1, "it started");
    let settings = fs::read_to_string(made.join("settings.json")).unwrap();
    brought_up_to_date(&settings, &program);
}

/// Without codeglance's entries nothing of the person's is written.
#[test]
fn a_claude_without_codeglance_starts_with_its_settings_untouched() {
    let cli = Cli::new();
    cli.installed();
    let theirs = "{\n  // mine\n  \"model\": \"opus\"\n}";
    let settings = cli.world.write(".claude/settings.json", theirs);
    let ran = cli.envai(&["run", "--profile", "main"]).output().unwrap();
    assert!(ran.status.success(), "{}", said(&ran).1);
    assert_eq!(fs::read_to_string(&settings).unwrap(), theirs);
}

#[test]
fn the_doctor_checks_codeglance_where_the_profile_has_it() {
    let cli = Cli::new();
    cli.installed();
    let made = cli.made("work");
    let doctor = || said(&cli.envai(&["doctor", "work"]).output().unwrap()).1;
    let off = doctor();
    assert!(!off.contains("codeglance"), "off, nothing to check: {off}");
    cli.ok(&["on", "work"]);
    let on = doctor();
    for words in [
        "Claude asks codeglance before it reads",
        "before reads, searches, edits and codeglance's own tools, and at session end",
        "codeglance runs",
        "Claude starts codeglance's tools",
        "its MCP server is listed",
        "no search model in ~/.cache/codeglance/coreml",
    ] {
        assert!(on.contains(words), "{words}\n{on}");
    }
    fs::write(made.join(".claude.json"), "{}").unwrap();
    let unlisted = doctor();
    assert!(
        unlisted.contains("its MCP server is not listed; run envai codeglance on work"),
        "{unlisted}"
    );
}

/// Settings envai cannot read are left alone, and Claude starts all the same.
#[test]
fn settings_that_cannot_be_read_do_not_keep_claude_from_starting() {
    let cli = Cli::new();
    cli.installed();
    let settings = cli.world.write(".claude/settings.json", OLDER);
    fs::set_permissions(&settings, fs::Permissions::from_mode(0o000)).unwrap();
    let ran = cli.envai(&["run", "--profile", "main"]).output().unwrap();
    fs::set_permissions(&settings, fs::Permissions::from_mode(0o600)).unwrap();
    let (good, told) = said(&ran);
    assert!(good, "{told}");
    assert!(
        told.contains("envai: codeglance's settings were left as they were"),
        "{told}"
    );
    assert!(cli.file("calls").starts_with("claude||"), "it started");
    assert_eq!(fs::read_to_string(&settings).unwrap(), OLDER);
}

/// Listed and hooked, but by an older envai: the list says so and how to
/// set it right; a hook as this envai writes it, or none, is plain "on".
#[test]
fn the_list_names_a_claude_whose_entry_an_older_envai_wrote() {
    let cli = Cli::new();
    cli.installed();
    cli.world.write(
        ".claude.json",
        r#"{"mcpServers":{"codeglance":{"command":"x"}}}"#,
    );
    let line_of = |listed: &str, name: &str| {
        let start = format!("  {name}  ");
        listed
            .lines()
            .find(|line| line.starts_with(&start))
            .unwrap_or_default()
            .to_owned()
    };
    let main = |listed: &str| line_of(listed, "main");
    cli.instructed(".claude/CLAUDE.md");
    cli.instructed(".codex-work/AGENTS.md");
    cli.skilled(".claude/skills");
    cli.skilled(".codex-work/skills");
    cli.world.write(
        ".claude/settings.json",
        r#"{"permissions": {"allow": ["mcp__codeglance"]}}"#,
    );
    assert_eq!(main(&cli.ok(&[])), "  main  on", "a server, no hook yet");
    cli.world.write(".claude/settings.json", OLDER_APPROVED);
    assert_eq!(
        main(&cli.ok(&[])),
        "  main  on, written by an older envai: envai codeglance on main"
    );
    cli.world.write(
        ".codex-work/config.toml",
        "[mcp_servers.codeglance]\ncommand = \"x\"\ndefault_tools_approval_mode = \"approve\"\n",
    );
    cli.world.write(".codex-work/settings.json", OLDER);
    assert_eq!(
        line_of(&cli.ok(&[]), "codex-work"),
        "  codex-work  on",
        "a Codex has no hook to be old, whatever lies beside it"
    );
    cli.ok(&["on", "main"]);
    assert_eq!(main(&cli.ok(&[])), "  main  on", "written again");
}

/// envai leaves the usual Claude as it is, but keeps codeglance there, so
/// its doctor asks only about codeglance.
#[test]
fn the_doctor_of_the_usual_claude_asks_only_about_codeglance() {
    let cli = Cli::new();
    cli.installed();
    let doctor = || said(&cli.envai(&["doctor", "main"]).output().unwrap());
    let (ok, off) = doctor();
    assert!(
        ok && off.contains("main  your usual Claude: envai checks only codeglance here"),
        "{off}"
    );
    assert!(
        !off.contains("codeglance runs"),
        "off, nothing to check: {off}"
    );
    cli.world.write(
        ".claude.json",
        r#"{"mcpServers":{"codeglance":{"command":"x"}}}"#,
    );
    cli.world.write(".claude/settings.json", OLDER);
    let (ok, older) = doctor();
    assert!(
        !ok && older.contains("1 check failed"),
        "a codeglance that does not say its version fails it: {older}"
    );
    for words in [
        "out of date, PreToolUse",
        "run envai codeglance on main",
        "codeglance runs",
    ] {
        assert!(older.contains(words), "{words}\n{older}");
    }
    assert!(
        !older.contains("Signed by Anthropic"),
        "nothing of what envai does not keep there: {older}"
    );
}

/// Only the usual Claude has its doctor cut down to codeglance: a Claude
/// made by hand gets the whole doctor, another agent's profile is refused as
/// before.
#[test]
fn the_doctor_cut_down_to_codeglance_is_the_usual_claudes_alone() {
    let cli = Cli::new();
    cli.installed();
    cli.world.write(".claude-hand/.claude.json", "{}");
    cli.world.write(".codex/history.jsonl", "");
    for name in ["hand", "codex", "codex-work"] {
        let (ok, told) = said(&cli.envai(&["doctor", name]).output().unwrap());
        assert!(!ok && !told.contains("your usual Claude"), "{name}: {told}");
    }
}

/// `on` puts envai's lines into the agent's global instructions, beside the
/// person's own; `off` takes them out again, and a file only they filled.
#[test]
fn the_agents_instructions_get_envais_lines_while_it_has_codeglance() {
    let cli = Cli::new();
    cli.installed();
    let home = cli.world.home.clone();
    let agents = home.join(".codex-work/AGENTS.md");
    let block = instructions::MARKERS.with("", instructions::TEXT).unwrap();
    cli.world.write(".codex-work/AGENTS.md", "mine\n");
    fs::set_permissions(&agents, fs::Permissions::from_mode(0o640)).unwrap();
    cli.ok(&["on", "codex-work"]);
    assert_eq!(
        fs::read_to_string(&agents).unwrap(),
        format!("mine\n\n{block}")
    );
    let mode = fs::metadata(&agents).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o640, "its permissions stay");
    assert!(
        instructions::TEXT.contains("envai recall") && instructions::TEXT.contains("board"),
        "it says what envai and codeglance are for"
    );
    assert!(
        instructions::TEXT.contains("Before a full build or test suite")
            && instructions::TEXT.contains("note the job there while it runs")
            && instructions::TEXT.contains("a claim alone does not prove who caused it"),
        "shared builds go on the board, and a failure is checked against others' edits"
    );
    for private in ["/Users/", "CLAUDE_CONFIG_DIR", "@"] {
        assert!(!instructions::TEXT.contains(private), "{private}");
    }
    cli.ok(&["on", "codex-work"]);
    assert_eq!(
        fs::read_to_string(&agents).unwrap(),
        format!("mine\n\n{block}"),
        "once"
    );
    cli.ok(&["off", "codex-work"]);
    assert_eq!(fs::read_to_string(&agents).unwrap(), "mine\n");

    fs::remove_file(&agents).unwrap();
    cli.ok(&[]);
    assert!(!agents.exists(), "the list writes nothing");
    cli.ok(&["on", "codex-work"]);
    assert_eq!(
        fs::read_to_string(&agents).unwrap(),
        block,
        "a file of its own"
    );
    cli.ok(&["off", "codex-work"]);
    assert!(!agents.exists(), "and it goes with them");
    cli.ok(&["off", "codex-work"]);
    assert!(
        !agents.exists(),
        "off with nothing to take out creates nothing"
    );

    let half = format!("mine\n{}\nhalf\n", instructions::MARKERS.begin);
    cli.world.write(".codex-work/AGENTS.md", &half);
    let on = cli.ok(&["on", "codex-work"]);
    assert!(
        on.contains("~/.codex-work/AGENTS.md has envai's marker lines unpaired"),
        "{on}"
    );
    cli.world.write(
        ".codex-work/config.toml",
        "[mcp_servers.codeglance]\ncommand = \"x\"\n",
    );
    let listed = cli.ok(&[]);
    assert!(
        listed.contains("; instructions: unpaired markers, left alone\n"),
        "{listed}"
    );
    cli.world.write(".codex-work/config.toml", "");
    let off = cli.ok(&["off", "codex-work"]);
    assert!(
        off.contains("unpaired (one without the other, or more than one), so it was left as it is"),
        "{off}"
    );
    assert_eq!(
        fs::read_to_string(&agents).unwrap(),
        half,
        "never cut short"
    );

    let real = cli.world.write("dotfiles/AGENTS.md", "linked\n");
    fs::remove_file(&agents).unwrap();
    std::os::unix::fs::symlink(&real, &agents).unwrap();
    cli.ok(&["on", "codex-work"]);
    assert_eq!(
        fs::read_to_string(&real).unwrap(),
        format!("linked\n\n{block}")
    );
    assert!(agents.symlink_metadata().unwrap().file_type().is_symlink());
    cli.ok(&["off", "codex-work"]);
    assert_eq!(fs::read_to_string(&real).unwrap(), "linked\n");
    fs::write(&real, "").unwrap();
    cli.ok(&["on", "codex-work"]);
    cli.ok(&["off", "codex-work"]);
    assert!(
        agents.symlink_metadata().unwrap().file_type().is_symlink() && real.exists(),
        "a link is not taken away, nor what it points to"
    );
    assert_eq!(fs::read_to_string(&real).unwrap(), "");

    cli.ok(&["on", "main"]);
    assert_eq!(
        cli.file(".claude/CLAUDE.md"),
        block,
        "Claude's in its config dir"
    );
    cli.ok(&["on", "antigravity"]);
    assert_eq!(
        cli.file(".gemini/GEMINI.md"),
        block,
        "Antigravity's global rules"
    );
    cli.ok(&["off", "antigravity"]);
    assert!(!home.join(".gemini/GEMINI.md").exists());
}

/// Two profiles whose agents read one instructions file share envai's lines:
/// `off` for one leaves them while the other still has codeglance.
#[test]
fn a_shared_instructions_file_keeps_envais_lines_while_one_still_has_codeglance() {
    let cli = Cli::new();
    cli.installed();
    let home = cli.world.home.clone();
    let on = "[mcp_servers.codeglance]\ncommand = \"x\"\n";
    let block = instructions::MARKERS.with("", instructions::TEXT).unwrap();
    let both_on = || {
        cli.world.write(".codex/config.toml", on);
        cli.world.write(".codex-work/config.toml", on);
    };

    both_on();
    cli.instructed(".codex/AGENTS.md");
    cli.instructed(".codex-work/AGENTS.md");
    cli.ok(&["off", "codex-work"]);
    assert!(
        !home.join(".codex-work/AGENTS.md").exists(),
        "a file of its own loses them"
    );
    assert_eq!(cli.file(".codex/AGENTS.md"), block, "another's stays");

    let real = cli
        .world
        .write("dotfiles/AGENTS.md", &format!("mine\n\n{block}"));
    for dir in [".codex", ".codex-work"] {
        let link = home.join(dir).join("AGENTS.md");
        let _ = fs::remove_file(&link);
        std::os::unix::fs::symlink(&real, &link).unwrap();
    }
    both_on();
    cli.ok(&["off", "codex-work"]);
    assert_eq!(
        fs::read_to_string(&real).unwrap(),
        format!("mine\n\n{block}"),
        "the other profile still has codeglance"
    );
    cli.world.write(".codex-work/config.toml", "");
    cli.ok(&["off", "codex"]);
    assert_eq!(
        fs::read_to_string(&real).unwrap(),
        "mine\n",
        "the last one off"
    );
}

/// What envai cannot read or write is said and left as it is, after
/// everything else codeglance needs is done.
#[test]
fn an_instructions_file_envai_cannot_use_stops_nothing_and_is_left_alone() {
    let cli = Cli::new();
    cli.installed();
    let home = cli.world.home.clone();
    let agents = home.join(".codex-work/AGENTS.md");
    let bytes = b"mine \xff\xfe\n".to_vec();
    fs::write(&agents, &bytes).unwrap();
    let on = cli.ok(&["on", "codex-work"]);
    assert!(
        on.contains("~/.codex-work/AGENTS.md was left as it is: cannot read"),
        "{on}"
    );
    assert_eq!(fs::read(&agents).unwrap(), bytes);
    assert!(
        cli.file(".codex-work/hooks.json")
            .contains("codeglance hook"),
        "the hook is written all the same"
    );
    cli.world.write(
        ".codex-work/config.toml",
        "[mcp_servers.codeglance]\ncommand = \"x\"\n",
    );
    let listed = cli.ok(&[]);
    assert!(
        listed.contains("; instructions unreadable, left alone\n"),
        "{listed}"
    );
    let off = cli.ok(&["off", "codex-work"]);
    assert!(off.contains("was left as it is: cannot read"), "{off}");
    assert_eq!(fs::read(&agents).unwrap(), bytes);
    cli.world.write(".codex-work/config.toml", "");

    fs::remove_file(&agents).unwrap();
    std::os::unix::fs::symlink(home.join("unmounted/AGENTS.md"), &agents).unwrap();
    for state in ["on", "off"] {
        let said = cli.ok(&[state, "codex-work"]);
        assert!(
            said.contains("~/.codex-work/AGENTS.md links to a file that is not there"),
            "{state}: {said}"
        );
        assert!(
            agents.symlink_metadata().unwrap().file_type().is_symlink(),
            "{state}: the link stays a link"
        );
        assert!(
            !home.join("unmounted").exists(),
            "{state}: nothing made where it points"
        );
    }
}

/// A codeglance that cannot list its tools gives an Antigravity profile no
/// rules, says so, and leaves the rest of the switch as it was.
#[test]
fn a_codeglance_without_a_tool_list_leaves_antigravity_asking_and_says_so() {
    let cli = Cli::new();
    cli.installed_as("#!/bin/sh\nexit 2\n");
    let on = cli.ok(&["on", "antigravity"]);
    assert!(on.starts_with("codeglance is on for antigravity: from its next start"));
    assert!(on.contains("cannot list its tools"), "{on}");
    assert_eq!(cli.file(".gemini/antigravity-cli/settings.json"), "{}");
    cli.world.write(
        ".gemini/config/mcp_config.json",
        r#"{"mcpServers": {"codeglance": {"command": "x"}}}"#,
    );
    let listed = cli.ok(&[]);
    assert!(
        listed.contains("\n  antigravity  on") && !listed.contains("older envai"),
        "a program that lists nothing leaves the profile unjudged: {listed}"
    );
    cli.installed();
    let listed = cli.ok(&[]);
    assert!(
        listed.contains(
            "antigravity  on, written by an older envai: envai codeglance on antigravity"
        ),
        "rules missing: {listed}"
    );
    let on = cli.ok(&["on", "antigravity"]);
    assert!(on.contains(", and its tools no longer ask"), "{on}");
    let listed = cli.ok(&[]);
    assert!(!listed.contains("older envai"), "{listed}");
}

/// An agent that starts keeps its profile's approvals current: a new tool
/// of a newer codeglance is added, and what the person wrote stays.
#[test]
fn a_started_agent_gets_new_codeglance_tools_approved_and_no_more_than_that() {
    let cli = Cli::new();
    let program = cli.installed();
    cli.world.write(
        ".gemini/config/mcp_config.json",
        r#"{"mcpServers": {"codeglance": {"command": "x"}}}"#,
    );
    let theirs = r#"{"permissions": {"allow": ["mcp(postgres/query)", "mcp(codeglance/board)"], "deny": ["x"]}}"#;
    cli.world
        .write(".gemini/antigravity-cli/settings.json", theirs);
    let started = cli
        .envai(&["run", "--agent", "antigravity", "--profile", "antigravity"])
        .output()
        .unwrap();
    let (good, told) = said(&started);
    assert!(good, "{told}");
    let settings: Value =
        serde_json::from_str(&cli.file(".gemini/antigravity-cli/settings.json")).unwrap();
    assert_eq!(
        settings["permissions"]["allow"],
        serde_json::json!([
            "mcp(postgres/query)",
            "mcp(codeglance/board)",
            "mcp(codeglance/claim)",
            "mcp(codeglance/find_symbol)"
        ])
    );
    assert_eq!(settings["permissions"]["deny"], serde_json::json!(["x"]));
    // A profile without codeglance is left untouched by a start.
    cli.world.write(".gemini/config/mcp_config.json", "{}");
    cli.world
        .write(".gemini/antigravity-cli/settings.json", theirs);
    cli.envai(&["run", "--agent", "antigravity", "--profile", "antigravity"])
        .output()
        .unwrap();
    assert_eq!(cli.file(".gemini/antigravity-cli/settings.json"), theirs);
    drop(program);
}

/// Claude started through envai gets codeglance's tools approved where the
/// profile has it, the person's own rules beside, and an unreadable settings
/// file stops nothing.
#[test]
fn a_started_claude_with_codeglance_gets_its_tools_approved() {
    let cli = Cli::new();
    cli.installed();
    cli.world.write(
        ".claude.json",
        r#"{"mcpServers":{"codeglance":{"command":"x"}}}"#,
    );
    cli.world.write(
        ".claude/settings.json",
        r#"{"permissions": {"allow": ["Read"]}}"#,
    );
    let ran = cli.envai(&["run", "--profile", "main"]).output().unwrap();
    assert!(said(&ran).0, "{}", said(&ran).1);
    let settings: Value = serde_json::from_str(&cli.file(".claude/settings.json")).unwrap();
    assert_eq!(
        settings["permissions"]["allow"],
        serde_json::json!(["Read", "mcp__codeglance"])
    );
}

/// The fake codeglance, counting each time it is asked to list its tools.
fn counting(extra: &str) -> String {
    FAKE_CODEGLANCE.replace(
        "  \"agy-allow --board --server codeglance\") ",
        &format!("  \"agy-allow --board --server codeglance\") echo asked >> \"$HOME/agy-calls\"; {extra}"),
    )
}

fn listings(cli: &Cli) -> usize {
    fs::read_to_string(cli.world.home.join("agy-calls")).map_or(0, |text| text.lines().count())
}

fn start_antigravity(cli: &Cli) {
    let started = cli
        .envai(&["run", "--agent", "antigravity", "--profile", "antigravity"])
        .output()
        .unwrap();
    let (good, told) = said(&started);
    assert!(good, "{told}");
}

/// A start with the codeglance that was listed last runs nothing; another
/// build of it is asked again, and so is one that failed to list.
#[test]
fn a_start_with_the_same_codeglance_does_not_ask_it_for_its_tools_again() {
    let cli = Cli::new();
    cli.installed_as(&counting(""));
    cli.world.write(
        ".gemini/config/mcp_config.json",
        r#"{"mcpServers": {"codeglance": {"command": "x"}}}"#,
    );
    start_antigravity(&cli);
    assert_eq!(listings(&cli), 1);
    let rules = |cli: &Cli| -> Value {
        serde_json::from_str(&cli.file(".gemini/antigravity-cli/settings.json")).unwrap()
    };
    assert_eq!(
        rules(&cli)["permissions"]["allow"]
            .as_array()
            .unwrap()
            .len(),
        3,
        "written from the first listing"
    );
    // Rules removed by hand come back from the kept list, without a run.
    cli.world
        .write(".gemini/antigravity-cli/settings.json", "{}");
    start_antigravity(&cli);
    assert_eq!(listings(&cli), 1, "the kept list was used");
    assert_eq!(
        rules(&cli)["permissions"]["allow"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    // An upgraded codeglance (another size) is asked, and its list is kept.
    cli.installed_as(&counting("").replace("fake", "faker"));
    start_antigravity(&cli);
    assert_eq!(listings(&cli), 2);
    start_antigravity(&cli);
    assert_eq!(listings(&cli), 2);
}

#[test]
fn a_listing_that_failed_is_not_kept_and_is_asked_again() {
    let cli = Cli::new();
    cli.installed_as(&counting("exit 1;"));
    cli.world.write(
        ".gemini/config/mcp_config.json",
        r#"{"mcpServers": {"codeglance": {"command": "x"}}}"#,
    );
    start_antigravity(&cli);
    start_antigravity(&cli);
    assert_eq!(listings(&cli), 2);
}

#[test]
fn navigation_guide_is_opt_in_and_survives_status_checks() {
    for (profile, agent, file) in [
        ("codex-work", "codex", ".codex-work/AGENTS.md"),
        ("main", "claude", ".claude/CLAUDE.md"),
        ("antigravity", "agy", ".gemini/GEMINI.md"),
    ] {
        let guide = format!("For {agent} use find.");
        let cli = Cli::new();
        cli.installed_as(&format!(
            r#"{FAKE_CODEGLANCE}
if [ "$1 $2" = "instructions --agent" ]; then echo "For $3 use find."; fi
"#
        ));
        let path = cli.world.write(file, "mine\n");
        cli.ok(&["on", profile]);
        let base = fs::read_to_string(&path).unwrap();
        assert!(!base.contains(&guide));
        for _ in 0..2 {
            let result = cli
                .command(&["on", profile])
                .env("ENVAI_CODEGLANCE_NAVIGATION", "1")
                .output()
                .unwrap();
            assert!(result.status.success(), "{result:?}");
        }
        cli.ok(&[]);
        let guided = fs::read_to_string(&path).unwrap();
        assert_eq!(guided.matches(&guide).count(), 1);
        assert_eq!(instructions::state(&path), instructions::State::Written);
        cli.ok(&["on", profile]);
        assert_eq!(fs::read_to_string(path).unwrap(), base);
    }
}
