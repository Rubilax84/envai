//! codeglance as envai sees it: where the program is found, the board it
//! shows, and its entries in a Claude profile's settings.

mod support;

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use envai::core::agent::AgentKind;
use envai::core::codeglance::{self, board_refusal, board_text, hooks, serve};
use serde_json::{Value, json};
use support::*;

const FULL_MATCHER_TEXT: &str = "Read|Bash|Edit|MultiEdit|Write|NotebookEdit|mcp__.*codeglance.*";
const FULL_MATCHER: &str = FULL_MATCHER_TEXT;

fn program_at(world: &World, path: &str, mode: u32) {
    let file = world.write(path, "#!/bin/sh\n");
    fs::set_permissions(file, fs::Permissions::from_mode(mode)).unwrap();
}

fn joined(world: &World, dirs: &[&str]) -> Option<OsString> {
    let dirs = dirs.iter().map(|dir| world.home.join(dir));
    Some(std::env::join_paths(dirs).unwrap())
}

#[test]
fn the_program_is_the_first_runnable_one_on_the_path_then_cargos() {
    let world = World::new();
    let home = &world.home;
    assert_eq!(codeglance::program(None, home), None, "nowhere");
    program_at(&world, ".cargo/bin/codeglance", 0o755);
    let cargos = home.join(".cargo/bin/codeglance");
    assert_eq!(codeglance::program(None, home), Some(cargos.clone()));
    program_at(&world, "plain/codeglance", 0o644);
    fs::create_dir_all(home.join("dir/codeglance")).unwrap();
    program_at(&world, "first/codeglance", 0o700);
    program_at(&world, "second/codeglance", 0o755);
    let path = |dirs: &[&str]| codeglance::program(joined(&world, dirs), home);
    assert_eq!(
        path(&["plain", "dir"]),
        Some(cargos),
        "not runnable, a folder"
    );
    assert_eq!(
        path(&["plain", "first", "second"]),
        Some(home.join("first/codeglance"))
    );
    fs::remove_file(home.join(".cargo/bin/codeglance")).unwrap();
    assert_eq!(path(&["plain"]), None);
    // The same folder by a path from wherever envai is: passed over.
    let here = std::env::current_dir().unwrap();
    let up = "../".repeat(here.components().count() - 1);
    let first = home.join("first");
    let relative = format!("{up}{}", first.strip_prefix("/").unwrap().display());
    assert!(std::path::Path::new(&relative).join("codeglance").exists());
    let given = Some(OsString::from(format!("{relative}::.")));
    assert_eq!(codeglance::program(given, home), None);
}

#[test]
fn it_is_installed_by_the_cargo_found_the_same_way() {
    let world = World::new();
    let home = &world.home;
    let path = || joined(&world, &["tools"]);
    let none = codeglance::install(path(), home).unwrap_err().to_string();
    assert_eq!(
        none,
        "cargo is not here: get it from https://rustup.rs, then run: cargo install --locked codeglance"
    );
    let log = home.join("told");
    let cargo = format!(
        "#!/bin/sh\necho \"$*\" >> '{}'\n[ -f '{}' ] && exit 101\nexit 0\n",
        log.display(),
        home.join("broken").display()
    );
    let file = world.write(".cargo/bin/cargo", &cargo);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    codeglance::install(path(), home).unwrap();
    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        "install --locked codeglance\n"
    );
    world.write("broken", "");
    let failed = codeglance::install(path(), home).unwrap_err().to_string();
    assert_eq!(failed, "cargo did not install codeglance");
    fs::rename(&file, home.join("tools-cargo")).unwrap();
    let file = world.write("tools/cargo", "#!/bin/sh\nexit 0\n");
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    codeglance::install(path(), home).unwrap();
    assert_eq!(
        fs::read_to_string(&log).unwrap().lines().count(),
        2,
        "the one on the path"
    );
    world.write("tools/cargo", "#!/no/such/shell\n");
    let unstarted = codeglance::install(path(), home).unwrap_err().to_string();
    assert_eq!(unstarted, "cannot start cargo");
}

#[test]
fn the_server_is_started_by_the_program_itself_and_the_board_loses_envais_line() {
    assert_eq!(
        serve(Path::new("/a b/codeglance")),
        ["/a b/codeglance", "serve"]
    );
    let said = "You are envai on this board.\nAt the board now: codex 5 (2 min).\n\
                You are envai on this board, says a note\nNothing new on the board.";
    assert_eq!(
        board_text(said),
        "At the board now: codex 5 (2 min).\n\
         You are envai on this board, says a note\nNothing new on the board."
    );
    assert_eq!(board_text(""), "");
    assert_eq!(
        board_text("- codex 5: \u{1b}]52;c;aGk=\u{7}done\u{1b}[2J"),
        "- codex 5: \u{FFFD}]52;c;aGk=\u{FFFD}done\u{FFFD}[2J",
        "what another agent wrote reaches the screen as text"
    );
}

const PROGRAM: &str = "/h/.cargo/bin/codeglance";

/// The command a hook of `program` is written as: the guard, then the program.
fn guarded(program: &str) -> String {
    format!("command -v {program} >/dev/null 2>&1 || exit 0; exec {program} hook")
}

fn hooks_in(settings: &str) -> Value {
    let value: Value = serde_json::from_str(settings).unwrap();
    value["hooks"].clone()
}

fn commands(hooks: &Value, event: &str) -> Vec<String> {
    let groups = hooks[event].as_array().cloned().unwrap_or_default();
    groups
        .iter()
        .flat_map(|group| group["hooks"].as_array().cloned().unwrap_or_default())
        .map(|hook| hook["command"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn its_entries_go_on_every_event_once_beside_everything_else() {
    let theirs = r#"{
  "model": "opus",
  "hooks": {
    "PreToolUse": [{"matcher": "Bash", "hooks": [{"type": "command", "command": "guard.sh"}]}],
    "Stop": [{"hooks": [{"type": "command", "command": "ding"}]}]
  }
}"#;
    for settings in ["", "{}", "{\"model\": \"opus\"}", theirs] {
        assert!(!hooks::has(settings), "{settings}");
        let with = hooks::CLAUDE.with(settings, PROGRAM).unwrap();
        assert!(hooks::has(&with), "{with}");
        let again = hooks::CLAUDE.with(&with, PROGRAM).unwrap();
        assert_eq!(again, with, "a second time changes nothing");
        let hooks = hooks_in(&with);
        let ours = guarded(PROGRAM);
        for event in [
            "PreToolUse",
            "SessionStart",
            "SessionEnd",
            "SubagentStart",
            "PostCompact",
            "UserPromptSubmit",
            "PostToolUse",
        ] {
            let found = commands(&hooks, event);
            assert_eq!(found.iter().filter(|c| **c == ours).count(), 1, "{event}");
        }
        let pre = hooks["PreToolUse"].as_array().unwrap();
        let mine = pre
            .iter()
            .find(|g| g["hooks"][0]["command"] == ours.as_str());
        assert_eq!(mine.unwrap()["matcher"], FULL_MATCHER);
        assert_eq!(mine.unwrap()["hooks"][0].get("timeout"), None);
        for event in ["SessionEnd", "SubagentStart"] {
            assert_eq!(hooks[event][0]["hooks"][0]["timeout"], 10, "{event}");
            assert_eq!(hooks[event][0].get("matcher"), None, "{event}");
        }
        assert_eq!(hooks["SessionStart"][0]["hooks"][0]["timeout"], 60);
        assert_eq!(hooks["SessionStart"][0].get("matcher"), None);
        if settings == theirs {
            assert_eq!(commands(&hooks, "PreToolUse")[0], "guard.sh");
            assert_eq!(commands(&hooks, "Stop"), ["ding"]);
            let value: Value = serde_json::from_str(&with).unwrap();
            assert_eq!(value["model"], "opus");
        }
        let without = hooks::without(&with).unwrap();
        assert!(!hooks::has(&without), "{without}");
        match settings == theirs {
            true => {
                let left = hooks_in(&without);
                assert_eq!(commands(&left, "PreToolUse"), ["guard.sh"]);
                assert_eq!(commands(&left, "Stop"), ["ding"]);
                assert_eq!(left.as_object().unwrap().len(), 2, "nothing empty is left");
            }
            false => assert_eq!(hooks_in(&without), Value::Null, "{without}"),
        }
    }
}

#[test]
fn it_is_known_by_its_name_and_word_wherever_the_program_lives() {
    let at = |command: &str| {
        let hooks = json!({"Stop": [{"hooks": [{"type": "command", "command": command}]}]});
        json!({ "hooks": hooks }).to_string()
    };
    for ours in [
        "codeglance hook",
        "/old/place/codeglance hook",
        "/x/codeglance  hook",
    ] {
        let settings = at(ours);
        assert!(hooks::has(&settings), "{ours}");
        let moved = hooks::CLAUDE.with(&settings, PROGRAM).unwrap();
        let hooks = hooks_in(&moved);
        assert_eq!(hooks["Stop"], Value::Null, "taken from where it stood");
        assert_eq!(commands(&hooks, "PostToolUse"), [guarded(PROGRAM)]);
    }
    for theirs in [
        "codeglance hook --loud",
        "codeglance serve",
        "my-codeglance hook",
        "codeglance",
        "/x/codeglance/other hook",
    ] {
        let settings = at(theirs);
        assert!(!hooks::has(&settings), "{theirs}");
        let without = hooks::without(&settings).unwrap();
        assert_eq!(commands(&hooks_in(&without), "Stop"), [theirs], "{theirs}");
    }
}

#[test]
fn hooks_it_cannot_read_are_not_touched() {
    for settings in [
        r#"{"hooks": []}"#,
        r#"{"hooks": "none"}"#,
        r#"{"hooks": {"PreToolUse": {"matcher": "x"}}}"#,
    ] {
        assert!(!hooks::has(settings), "{settings}");
        assert!(hooks::CLAUDE.with(settings, PROGRAM).is_err(), "{settings}");
    }
    let odd = r#"{"hooks": {"Stop": 1, "PostToolUse": [{"matcher": "x"}]}}"#;
    let without = hooks::without(odd).unwrap();
    assert_eq!(
        hooks_in(&without),
        json!({"Stop": 1, "PostToolUse": [{"matcher": "x"}]})
    );
}

#[test]
fn each_agent_is_told_its_own_way_and_read_where_it_keeps_its_servers() {
    let command = serve(Path::new("/b/codeglance"));
    let words = |args: Vec<String>| args.join(" ");
    let said: Vec<(String, String)> = AgentKind::ALL
        .map(|kind| {
            let agent = kind.agent();
            let added = words(agent.add_server("codeglance", &command));
            (added, words(agent.remove_server("codeglance")))
        })
        .into();
    assert_eq!(
        said,
        [
            (
                "mcp add --scope user codeglance -- /b/codeglance serve",
                "mcp remove --scope user codeglance"
            ),
            (
                "mcp add codeglance -- /b/codeglance serve",
                "mcp remove codeglance"
            ),
            (
                "mcp add codeglance -- /b/codeglance serve",
                "mcp remove codeglance"
            ),
        ]
        .map(|(add, remove)| (add.to_owned(), remove.to_owned()))
    );

    let world = World::new();
    let home = &world.home;
    let listed = |kind: AgentKind, profile: &str| {
        kind.agent()
            .lists_server(&home.join(profile), home, "codeglance")
    };
    let servers = r#"{"mcpServers": {"codeglance": {"command": "x"}}}"#;
    let others =
        r#"{"mcpServers": {"other": {}}, "projects": {"/a": {"mcpServers": {"codeglance": {}}}}}"#;
    for (kind, profile, file) in [
        (
            AgentKind::Claude,
            ".claude-work",
            ".claude-work/.claude.json",
        ),
        (AgentKind::Claude, ".claude", ".claude.json"),
        (
            AgentKind::Antigravity,
            ".gemini/antigravity-cli",
            ".gemini/config/mcp_config.json",
        ),
    ] {
        assert!(!listed(kind, profile), "{file}: nothing yet");
        world.write(file, "{broken");
        assert!(!listed(kind, profile), "{file}: unreadable");
        world.write(file, others);
        assert!(!listed(kind, profile), "{file}: only for a folder");
        world.write(file, servers);
        assert!(listed(kind, profile), "{file}");
        let command = kind
            .agent()
            .server_command(&home.join(profile), home, "codeglance");
        assert_eq!(command.as_deref(), Some("x"), "{file}");
        world.write(file, r#"{"mcpServers": {"codeglance": {"url": "u"}}}"#);
        let command = kind
            .agent()
            .server_command(&home.join(profile), home, "codeglance");
        assert_eq!(
            command.as_deref(),
            Some(""),
            "{file}: one that starts nothing"
        );
    }
    let codex = |config: &str| {
        world.write(".codex-work/config.toml", config);
        listed(AgentKind::Codex, ".codex-work")
    };
    assert!(!codex(""));
    assert!(!codex(
        "[mcp_servers.codeglance-old]\n# [mcp_servers.codeglance]"
    ));
    assert!(codex(
        "model = \"x\"\n\n  [mcp_servers.codeglance]  \ncommand = \"c\""
    ));
    assert!(codex("[mcp_servers.\"codeglance\"]"));
    assert!(codex(
        "[ mcp_servers . 'codeglance' ] # mine\ncommand = \"c\""
    ));
    assert!(codex("[mcp_servers]\ncodeglance = { command = \"c\" }"));
    assert!(codex("mcp_servers.codeglance.command = \"c\""));
    let command = |config: &str| {
        world.write(".codex-work/config.toml", config);
        AgentKind::Codex
            .agent()
            .server_command(&home.join(".codex-work"), home, "codeglance")
    };
    assert_eq!(
        command("[mcp_servers.codeglance]\ncommand = \"/b/codeglance\"").as_deref(),
        Some("/b/codeglance")
    );
    assert_eq!(
        command("[mcp_servers.codeglance]\ncommand = 1").as_deref(),
        Some(""),
        "a command that is no text starts nothing envai knows"
    );
    assert_eq!(command("").as_deref(), None);
    assert!(!codex("notes = \"\"\"\n[mcp_servers.codeglance]\n\"\"\"\n"));
    assert!(!codex("[mcp_servers]\ncodeglance = \"c\""));
    assert!(!codex("mcp_servers = 1"));
    assert!(!codex("[mcp_servers.codeglance]\n[broken"));
}

#[test]
fn a_path_the_shell_would_misread_is_quoted_and_still_known() {
    let world = World::new();
    let dir = world.home.join("it's $(odd) dir");
    fs::create_dir_all(&dir).unwrap();
    let ran = world.home.join("ran");
    let program = dir.join("codeglance");
    let script = format!("#!/bin/sh\necho \"$*\" > '{}'\n", ran.display());
    fs::write(&program, script).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let program = program.to_string_lossy().into_owned();
    let with = hooks::CLAUDE.with("{}", &program).unwrap();
    assert!(hooks::has(&with), "{with}");
    assert_eq!(hooks::CLAUDE.with(&with, &program).unwrap(), with, "once");
    let command = commands(&hooks_in(&with), "PostCompact").remove(0);
    assert!(
        command.starts_with("command -v '") && command.ends_with("' hook"),
        "{command}"
    );
    let status = std::process::Command::new("/bin/sh")
        .args(["-c", &command])
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(fs::read_to_string(&ran).unwrap(), "hook\n", "run as itself");
    assert!(!world.home.join("odd").exists());
    let without = hooks::without(&with).unwrap();
    assert_eq!(hooks_in(&without), Value::Null);
    let plain = hooks::CLAUDE.with("{}", PROGRAM).unwrap();
    let command = commands(&hooks_in(&plain), "PostCompact").remove(0);
    assert_eq!(command, guarded(PROGRAM), "a plain path stays as it is");
    for theirs in [
        "'/a b/codeglance'x hook",
        "/a b/codeglance hook",
        "codeglancehook",
    ] {
        let settings = json!({"hooks": {"Stop": [{"hooks": [{"command": theirs}]}]}}).to_string();
        assert!(!hooks::has(&settings), "{theirs}");
    }
    let quoted = json!({"hooks": {"Stop": [{"hooks": [{"command": "'/a b/codeglance' hook"}]}]}});
    assert!(hooks::has(&quoted.to_string()));
}

#[test]
fn every_agent_is_installed_its_own_way_and_found_where_it_lands() {
    let lines = AgentKind::ALL.map(|kind| kind.agent().getting().line());
    assert_eq!(
        lines,
        [
            "npm install -g @anthropic-ai/claude-code",
            "npm install -g @openai/codex",
            "curl -fsSL https://antigravity.google/cli/install.sh | bash"
        ]
    );
    let world = World::new();
    let home = &world.home;
    let path = || joined(&world, &["bin"]);
    let agy = AgentKind::Antigravity;
    assert!(!agy.is_installed(path(), home));
    program_at(&world, ".local/bin/agy", 0o755);
    assert!(agy.is_installed(None, home), "where its installer puts it");
    program_at(&world, ".local/bin/codex", 0o755);
    assert!(
        !AgentKind::Codex.is_installed(path(), home),
        "npm puts it on PATH"
    );
    program_at(&world, "bin/codex", 0o755);
    assert!(AgentKind::Codex.is_installed(path(), home));
    assert!(!AgentKind::Codex.is_installed(None, home));
    let npm = AgentKind::Claude.agent().getting();
    let none = npm.run(path(), home).unwrap_err().to_string();
    assert_eq!(
        none,
        "npm is not here: get it from https://nodejs.org, then run: \
         npm install -g @anthropic-ai/claude-code"
    );
    let log = world.home.join("told");
    let fake = format!("#!/bin/sh\necho \"$*\" >> '{}'\nexit 1\n", log.display());
    let file = world.write("bin/npm", &fake);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    let failed = npm.run(path(), home).unwrap_err().to_string();
    assert_eq!(failed, "npm did not install @anthropic-ai/claude-code");
    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        "install -g @anthropic-ai/claude-code\n"
    );
}

/// A fake `curl` printing a script, ending with `fetched`, and a fake shell
/// keeping what it was given, ending with `ran`.
fn installers(world: &World, fetched: i32, ran: i32) {
    let told = world.home.join("told");
    let curl = format!(
        "#!/bin/sh\necho \"$*\" > '{}'\necho 'the script'\nexit {fetched}\n",
        told.display()
    );
    let given = world.home.join("given");
    let shell = format!("#!/bin/sh\ncat > '{}'\nexit {ran}\n", given.display());
    for (name, text) in [("bin/curl", curl), ("bin/bash", shell)] {
        let file = world.write(name, &text);
        fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn an_install_script_is_given_to_its_shell_by_a_pipe() {
    let world = World::new();
    let home = &world.home;
    let path = || joined(&world, &["bin"]);
    let script = AgentKind::Antigravity.agent().getting();
    let url = "https://antigravity.google/cli/install.sh";
    let fails = || script.run(path(), home).unwrap_err().to_string();
    let line = format!("curl -fsSL {url} | bash");
    assert_eq!(
        fails(),
        format!("curl is not here: get it from https://curl.se, then run: {line}")
    );
    installers(&world, 0, 0);
    fs::remove_file(home.join("bin/bash")).unwrap();
    assert_eq!(
        fails(),
        format!("bash is not here: get it from https://curl.se, then run: {line}")
    );
    installers(&world, 0, 0);
    script.run(path(), home).unwrap();
    assert_eq!(
        fs::read_to_string(home.join("told")).unwrap(),
        format!("-fsSL {url}\n")
    );
    assert_eq!(
        fs::read_to_string(home.join("given")).unwrap(),
        "the script\n",
        "the shell got the script"
    );
    installers(&world, 22, 0);
    assert_eq!(fails(), format!("curl could not fetch {url}"));
    installers(&world, 0, 1);
    assert_eq!(fails(), format!("the installer from {url} did not finish"));
    installers(&world, 22, 1);
    fs::remove_file(home.join("given")).unwrap();
    assert_eq!(
        fails(),
        format!("curl could not fetch {url}"),
        "a failed fetch is told before what the shell made of nothing"
    );
    assert!(!home.join("given").exists(), "half a script is never run");
    let nothing = "#!/bin/sh\nexit 0\n";
    fs::write(home.join("bin/curl"), nothing).unwrap();
    assert_eq!(
        fails(),
        format!("curl could not fetch {url}"),
        "nothing came"
    );
    assert!(!home.join("given").exists());
    installers(&world, 0, 0);
    world.write("bin/bash", "#!/nowhere/sh\n");
    assert_eq!(fails(), "cannot start bash");
    world.write("bin/curl", "#!/nowhere/sh\n");
    assert_eq!(fails(), "cannot start curl");
}

/// A hook an older envai wrote is brought to the current one before a
/// Claude starts; settings without it are left exactly as they are.
#[test]
fn an_older_hook_is_brought_to_the_current_one_and_no_hook_is_added() {
    let older = r#"{
  "model": "opus",
  "hooks": {
    "PreToolUse": [
      {"matcher": "Read|Bash", "hooks": [{"type": "command", "command": "/old/codeglance hook"}]}
    ]
  }
}"#;
    let current = hooks::CLAUDE.current(older, "/new/codeglance").unwrap();
    let read: serde_json::Value = serde_json::from_str(&current).unwrap();
    assert_eq!(read["model"], "opus");
    let pre = read["hooks"]["PreToolUse"].as_array().unwrap();
    assert_eq!(pre.len(), 1, "{current}");
    assert_eq!(pre[0]["matcher"], FULL_MATCHER);
    assert_eq!(pre[0]["hooks"][0]["command"], guarded("/new/codeglance"));
    assert_eq!(
        hooks::CLAUDE.current(&current, "/new/codeglance").unwrap(),
        current
    );
    let none = "{\n  // mine\n  \"model\": \"opus\"\n}";
    assert_eq!(
        hooks::CLAUDE.current(none, "/new/codeglance").unwrap(),
        none
    );
    assert_eq!(hooks::CLAUDE.current("", "/new/codeglance").unwrap(), "");
}

/// Someone else's entry in the same group as an older one of ours, and one
/// of their own beside it, stay as they were when ours is brought up to date.
#[test]
fn bringing_ours_up_to_date_keeps_every_other_hook() {
    let older = r#"{
  "hooks": {
    "PreToolUse": [
      {"matcher": "Read|Bash", "hooks": [
        {"type": "command", "command": "/old/codeglance hook"},
        {"type": "command", "command": "audit.sh"}
      ]},
      {"matcher": "Edit", "hooks": [{"type": "command", "command": "fmt.sh"}]}
    ],
    "Stop": [{"hooks": [{"type": "command", "command": "ding"}]}]
  }
}"#;
    let current = hooks::CLAUDE.current(older, "/new/codeglance").unwrap();
    let read = hooks_in(&current);
    assert_eq!(
        commands(&read, "PreToolUse"),
        ["audit.sh", "fmt.sh", guarded("/new/codeglance").as_str()],
        "{current}"
    );
    let pre = read["PreToolUse"].as_array().unwrap();
    assert_eq!(pre[0]["matcher"], "Read|Bash", "theirs keeps its matcher");
    assert_eq!(pre[1]["matcher"], "Edit");
    assert_eq!(pre[2]["matcher"], FULL_MATCHER);
    assert_eq!(commands(&read, "Stop"), ["ding"]);
    assert!(hooks::is_whole(&current));
}

#[test]
fn ours_is_whole_only_when_every_entry_of_ours_looks_at_every_tool() {
    let whole = hooks::CLAUDE.with("", PROGRAM).unwrap();
    assert!(hooks::is_whole(&whole));
    let narrow = whole.replace(FULL_MATCHER_TEXT, "Read|Bash");
    assert!(hooks::has(&narrow) && !hooks::is_whole(&narrow), "{narrow}");
    let theirs = r#"{"hooks": {"PreToolUse": [{"matcher": "Read|Bash|Edit|MultiEdit|Write|NotebookEdit|mcp__.*codeglance.*",
        "hooks": [{"type": "command", "command": "guard.sh"}]}]}}"#;
    assert!(
        !hooks::is_whole(theirs),
        "someone else's matcher is not ours"
    );
    let twice = r#"{"hooks": {"PreToolUse": [
        {"matcher": "Read|Bash|Edit|MultiEdit|Write|NotebookEdit|mcp__.*codeglance.*", "hooks": [{"type": "command", "command": "codeglance hook"}]},
        {"matcher": "Read", "hooks": [{"type": "command", "command": "codeglance hook"}]}]}}"#;
    assert!(
        !hooks::is_whole(twice),
        "one narrow entry of ours is enough"
    );
    let elsewhere = r#"{"hooks": {"SessionStart": [{"hooks": [{"type": "command", "command": "codeglance hook"}]}]}}"#;
    assert!(hooks::has(elsewhere) && !hooks::is_whole(elsewhere));
    for unread in ["", "{}", "{\"hooks\": 1}", "not json"] {
        assert!(!hooks::is_whole(unread), "{unread}");
    }
}

/// A refusal names the folder the panel's title already shows: as "this
/// folder", without the quotes and the full path codeglance gives a terminal.
#[test]
fn a_board_refusal_says_this_folder_instead_of_its_path() {
    assert_eq!(
        board_refusal(
            "codeglance: `/private/tmp` is not inside a git repository, and no directory right under it is one\n"
        ),
        "this folder is not inside a git repository, and no directory right under it is one"
    );
    assert_eq!(
        board_refusal("codeglance: `~/x` holds no `git` repository"),
        "this folder holds no git repository",
        "a quoted word that is no path only loses its quotes"
    );
    assert_eq!(
        board_refusal("codeglance: a `half quote"),
        "a `half quote",
        "an unpaired quote is left as it is"
    );
    assert_eq!(
        board_refusal("cannot open the board\n"),
        "cannot open the board"
    );
    assert_eq!(
        board_refusal("codeglance: /usr/bin/git failed in `~/x`"),
        "/usr/bin/git failed in this folder",
        "a path outside the quotes stays"
    );
    for said in ["x\u{1b}[2Jy", "a `half\u{1b}[2J quote"] {
        assert!(!board_refusal(said).contains('\u{1b}'), "{said:?}");
    }
}

#[test]
fn homebrew_installs_the_ready_binary_where_brew_is_and_cargo_builds_it_elsewhere() {
    let world = World::new();
    let home = &world.home;
    let path = || joined(&world, &["tools"]);
    assert_eq!(
        codeglance::getting(path()).line(),
        "cargo install --locked codeglance"
    );
    let log = home.join("told");
    let brew = world.write(
        "tools/brew",
        &format!("#!/bin/sh\necho \"$*\" >> '{}'\n", log.display()),
    );
    fs::set_permissions(&brew, fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(
        codeglance::getting(path()).line(),
        "brew install rubilax84/tap/codeglance"
    );
    codeglance::install(path(), home).unwrap();
    assert_eq!(
        fs::read_to_string(&log).unwrap(),
        "install rubilax84/tap/codeglance\n",
        "no cargo needed"
    );
    assert_eq!(
        codeglance::getting(None).line(),
        "cargo install --locked codeglance"
    );
}

#[test]
fn an_installed_one_is_brought_up_to_date_the_way_it_was_installed() {
    let world = World::new();
    let home = &world.home;
    let linked = brewed_at(&world);
    assert_eq!(
        codeglance::upgrading(Some(&linked), None).line(),
        "brew upgrade rubilax84/tap/codeglance",
        "Homebrew's link into its cellar"
    );
    program_at(&world, ".cargo/bin/codeglance", 0o755);
    assert_eq!(
        codeglance::upgrading(Some(&home.join(".cargo/bin/codeglance")), None).line(),
        "cargo install --locked codeglance"
    );
    assert_eq!(
        codeglance::upgrading(Some(&home.join("gone/codeglance")), None).line(),
        "cargo install --locked codeglance",
        "one that is gone is built again"
    );
    let brew = world.write("tools/brew", "#!/bin/sh\n");
    fs::set_permissions(&brew, fs::Permissions::from_mode(0o755)).unwrap();
    let path = joined(&world, &["tools"]);
    assert_eq!(
        codeglance::upgrading(None, path).line(),
        "brew install rubilax84/tap/codeglance",
        "none installed: installed the way this Mac installs it"
    );
    assert_eq!(
        codeglance::upgrading(None, None).line(),
        "cargo install --locked codeglance"
    );
}

/// Homebrew's copy: a link in its `bin` into the cellar.
fn brewed_at(world: &World) -> std::path::PathBuf {
    program_at(world, "brew/Cellar/codeglance/0.3.3/bin/codeglance", 0o755);
    let linked = world.home.join("brew/bin/codeglance");
    fs::create_dir_all(linked.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(
        world
            .home
            .join("brew/Cellar/codeglance/0.3.3/bin/codeglance"),
        &linked,
    )
    .unwrap();
    linked
}

#[test]
fn every_copy_is_found_once_in_the_order_the_program_is() {
    let world = World::new();
    let home = &world.home;
    assert!(codeglance::copies(None, home).is_empty(), "nowhere");
    let linked = brewed_at(&world);
    program_at(&world, ".cargo/bin/codeglance", 0o755);
    program_at(&world, "plain/codeglance", 0o644);
    let path = joined(
        &world,
        &[
            "brew/bin",
            "plain",
            "brew/bin",
            "brew/Cellar/codeglance/0.3.3/bin",
        ],
    );
    assert_eq!(
        codeglance::copies(path.clone(), home),
        [linked, home.join(".cargo/bin/codeglance")],
        "a folder named twice and the link's own file count once; not runnable is none"
    );
    assert_eq!(
        codeglance::copies(path.clone(), home).first(),
        codeglance::program(path, home).as_ref()
    );
}

fn one_hook(command: &str) -> String {
    json!({"hooks": {"Stop": [{"hooks": [{"type": "command", "command": command}]}]}}).to_string()
}

/// What an older envai wrote (the plain command) and what this one writes
/// (behind the guard) are both its entries: found, listed, taken out.
#[test]
fn plain_and_guarded_entries_are_both_ours_and_both_taken_out() {
    for program in [
        "/h/bin/codeglance",
        "/h/my bin/codeglance",
        "/h/it's/codeglance",
    ] {
        let written = hooks::CLAUDE.with("{}", program).unwrap();
        let command = commands(&hooks_in(&written), "PostCompact").remove(0);
        assert!(command.starts_with("command -v "), "{command}");
        let plain = command.split_once("; exec ").unwrap().1.to_owned();
        for ours in [command, plain] {
            let settings = one_hook(&ours);
            assert!(hooks::has(&settings), "{ours}");
            assert_eq!(hooks::positions(&settings), [("Stop".to_owned(), 0, 0)]);
            let without = hooks::without(&settings).unwrap();
            assert_eq!(hooks_in(&without), Value::Null, "{ours}");
            let current = hooks::CLAUDE.current(&settings, program).unwrap();
            let now = commands(&hooks_in(&current), "PostCompact");
            assert_eq!(now.len(), 1, "{ours}");
            assert!(now[0].starts_with("command -v "), "{ours}");
            assert_eq!(hooks_in(&current)["Stop"], Value::Null, "moved, not copied");
        }
    }
}

/// A guard counts only when it tests the program it then runs; any other
/// command that merely looks like one is somebody else's.
#[test]
fn a_guard_that_tests_another_program_or_runs_another_word_is_not_ours() {
    for theirs in [
        "command -v /x/other >/dev/null 2>&1 || exit 0; exec /x/codeglance hook",
        "command -v /x/codeglance >/dev/null 2>&1 || exit 0; exec /x/codeglance serve",
        "command -v /x/codeglance >/dev/null 2>&1 || exit 0; exec /x/other hook",
        "command -v /x/codeglance; exec /x/codeglance hook",
        "true; exec /x/codeglance hook",
    ] {
        let settings = one_hook(theirs);
        assert!(!hooks::has(&settings), "{theirs}");
        let without = hooks::without(&settings).unwrap();
        assert_eq!(commands(&hooks_in(&without), "Stop"), [theirs], "{theirs}");
    }
}

fn shell(command: &str, stdin: &str) -> std::process::Output {
    use std::io::Write;
    let mut child = std::process::Command::new("/bin/sh")
        .args(["-c", command])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    // A command that ends without reading its input (the guard, where the
    // program is gone) may close the pipe first: that is no failure here.
    match child.stdin.take().unwrap().write_all(stdin.as_bytes()) {
        Err(error) if error.kind() != std::io::ErrorKind::BrokenPipe => panic!("{error}"),
        _ => {}
    }
    child.wait_with_output().unwrap()
}

/// The guard in a real shell: no program is no error and no output; a
/// program there gets the agent's stdin and its stdout and status (2, which
/// blocks) come back unchanged.
#[test]
fn the_guard_is_silent_without_the_program_and_transparent_with_it() {
    let world = World::new();
    let dir = world.home.join("a dir");
    fs::create_dir_all(&dir).unwrap();
    let program = dir.join("codeglance");
    let command_of = |program: &Path| {
        let written = hooks::CLAUDE
            .with("{}", &program.to_string_lossy())
            .unwrap();
        commands(&hooks_in(&written), "PostCompact").remove(0)
    };
    let command = command_of(&program);
    let gone = shell(&command, "{}");
    assert_eq!(gone.status.code(), Some(0), "missing: no failure");
    assert!(gone.stdout.is_empty() && gone.stderr.is_empty(), "silent");
    fs::write(&program, "#!/bin/sh\necho \"got:$(cat) $*\"\nexit 2\n").unwrap();
    // A file there but not executable is left to the shell: macOS's sh
    // passes over it, dash (Linux) finds it and exec answers 126. A package
    // manager never leaves one so, it swaps a whole program for another.
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let ran = shell(&command, "in");
    assert_eq!(ran.status.code(), Some(2), "its own status, blocking kept");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "got:in hook\n");
    assert!(ran.stderr.is_empty());
}

/// Claude's list: the old matcher is widened in place, the events an older
/// envai never wrote are added, and someone else's hook beside ours stays.
#[test]
fn an_old_matcher_is_widened_and_the_new_events_are_added_beside_theirs() {
    let older = r#"{"hooks": {
      "PreToolUse": [
        {"matcher": "Read|Bash|mcp__.*codeglance.*", "hooks": [{"type": "command", "command": "/old/codeglance hook"}]},
        {"matcher": "Edit", "hooks": [{"type": "command", "command": "fmt.sh"}]}],
      "SessionEnd": [{"hooks": [{"type": "command", "command": "bye.sh"}]}],
      "SubagentStart": [{"hooks": [{"type": "command", "command": "hi.sh"}]}]}}"#;
    let gaps = hooks::gaps(older);
    assert!(gaps.contains(&"PreToolUse"), "{gaps:?}");
    assert!(gaps.contains(&"SessionEnd") && gaps.contains(&"SubagentStart"));
    let now = hooks::CLAUDE.current(older, "/new/codeglance").unwrap();
    assert!(hooks::is_whole(&now), "{now}");
    assert!(hooks::gaps(&now).is_empty());
    let read = hooks_in(&now);
    assert_eq!(
        commands(&read, "SessionEnd"),
        ["bye.sh", guarded("/new/codeglance").as_str()]
    );
    assert_eq!(
        commands(&read, "SubagentStart"),
        ["hi.sh", guarded("/new/codeglance").as_str()]
    );
    assert_eq!(
        commands(&read, "PreToolUse"),
        ["fmt.sh", guarded("/new/codeglance").as_str()]
    );
    assert_eq!(read["PreToolUse"][1]["matcher"], FULL_MATCHER);
    let off = hooks::without(&now).unwrap();
    let left = hooks_in(&off);
    assert_eq!(commands(&left, "SessionEnd"), ["bye.sh"]);
    assert_eq!(commands(&left, "SubagentStart"), ["hi.sh"]);
    assert_eq!(commands(&left, "PreToolUse"), ["fmt.sh"]);
    assert_eq!(left.as_object().unwrap().len(), 3);
}

/// The gaps name exactly what is missing: an old matcher is PreToolUse, a
/// hook from before the two events lacks them, a whole one and none at all.
#[test]
fn the_gaps_name_what_is_missing_where_ours_is_older() {
    let whole = hooks::CLAUDE.with("{}", PROGRAM).unwrap();
    assert!(hooks::gaps(&whole).is_empty());
    let old_matcher = whole.replace(FULL_MATCHER_TEXT, "Read|Bash|mcp__.*codeglance.*");
    assert_eq!(hooks::gaps(&old_matcher), ["PreToolUse"]);
    let mut value: Value = serde_json::from_str(&whole).unwrap();
    let list = value["hooks"].as_object_mut().unwrap();
    list.remove("SessionEnd");
    list.remove("SubagentStart");
    let gaps = hooks::gaps(&value.to_string());
    assert_eq!(gaps, ["SessionEnd", "SubagentStart"]);
    assert!(hooks::has(&value.to_string()) && !hooks::is_whole(&value.to_string()));
    assert_eq!(hooks::gaps("{}").len(), 7, "none at all: every event");
}

/// Codex has no such events and its matcher stays the one without the edit
/// tools: it edits through apply_patch.
#[test]
fn codex_keeps_its_list_without_the_edit_tools_and_the_two_events() {
    let written = hooks::CODEX.with("{}", PROGRAM).unwrap();
    let read = hooks_in(&written);
    assert_eq!(
        read["PreToolUse"][0]["matcher"],
        "Read|Bash|mcp__.*codeglance.*"
    );
    assert_eq!(read.as_object().unwrap().len(), 4, "{written}");
    assert!(read.get("SessionEnd").is_none() && read.get("SubagentStart").is_none());
}

#[test]
fn the_persons_own_empty_groups_and_events_stay_when_ours_go() {
    let theirs = r#"{"hooks": {
  "Stop": [],
  "PreToolUse": [{"matcher": "Bash", "hooks": []}],
  "Notification": [{"hooks": [{"type": "command", "command": "ding"}]}]
}}"#;
    let with = hooks::CLAUDE.with(theirs, PROGRAM).unwrap();
    let kept = |settings: &str| {
        let hooks = hooks_in(settings);
        assert_eq!(hooks["Stop"], json!([]), "{settings}");
        let empty = json!({"matcher": "Bash", "hooks": []});
        assert!(
            hooks["PreToolUse"].as_array().unwrap().contains(&empty),
            "{settings}"
        );
        assert_eq!(commands(&hooks, "Notification"), ["ding"]);
    };
    kept(&with);
    let without = hooks::without(&with).unwrap();
    kept(&without);
    assert_eq!(
        hooks_in(&without),
        hooks_in(theirs),
        "only what envai wrote is gone"
    );
    let moved = hooks::CLAUDE
        .current(&with, "/elsewhere/codeglance")
        .unwrap();
    kept(&moved);
}

#[test]
fn a_group_ours_shares_with_theirs_keeps_theirs_and_one_of_ours_alone_goes() {
    let shared = json!({"hooks": {"Stop": [{"hooks": [
        {"type": "command", "command": "codeglance hook"},
        {"type": "command", "command": "ding"}
    ]}], "PostCompact": [{"hooks": [{"type": "command", "command": "codeglance hook"}]}]}})
    .to_string();
    let without = hooks::without(&shared).unwrap();
    let hooks = hooks_in(&without);
    assert_eq!(commands(&hooks, "Stop"), ["ding"]);
    assert_eq!(
        hooks["PostCompact"],
        Value::Null,
        "emptied by envai, so gone"
    );
}
