//! `envai room` as a person and as agents use it: a room opened, its MCP
//! server started twice as two agents would, a whole discussion held over
//! it, and what `start` refuses or reports. The agents are stand-in scripts,
//! never the real ones, and HOME is the test world's.
mod support;

use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::process::{Child, ChildStdin, ChildStdout, Stdio};

use serde_json::{Value, json};
use support::cli::{Cli, said};

fn envai(cli: &Cli, args: &[&str]) -> (bool, String) {
    said(&cli.envai(args).output().unwrap())
}

fn ok(cli: &Cli, args: &[&str]) -> String {
    let (good, text) = envai(cli, args);
    assert!(good, "{args:?}: {text}");
    text
}

fn fails(cli: &Cli, args: &[&str]) -> String {
    let (good, text) = envai(cli, args);
    assert!(!good, "{args:?}: {text}");
    text
}

fn two_member_room(cli: &Cli) {
    ok(
        cli,
        &[
            "room",
            "open",
            "plan",
            "--topic",
            "How to cache?",
            "--member",
            "Клод=claude",
            "--member",
            "Кодекс=codex",
            "--rounds",
            "3",
        ],
    );
}

/// One agent's connection: the server as an agent starts it.
struct Agent {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
    next: u64,
}

impl Agent {
    fn start(cli: &Cli) -> Self {
        let mut child = cli
            .envai(&["room", "serve"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        let mut agent = Self {
            child,
            input,
            output,
            next: 1,
        };
        let hello = agent.ask("initialize", json!({ "protocolVersion": "2025-06-18" }));
        assert_eq!(hello["result"]["serverInfo"]["name"], "envai-room");
        writeln!(
            agent.input,
            r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#
        )
        .unwrap();
        agent
    }

    fn ask(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        let request = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        writeln!(self.input, "{request}").unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let answer: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(answer["id"], id, "{answer}");
        answer
    }

    /// The text a tool answered, and whether it was an error.
    fn tool(&mut self, name: &str, args: Value) -> (String, bool) {
        let answer = self.ask("tools/call", json!({ "name": name, "arguments": args }));
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str().unwrap().to_owned();
        (text, result["isError"].as_bool().unwrap())
    }

    fn says(&mut self, name: &str, args: Value) -> String {
        let (text, error) = self.tool(name, args);
        assert!(!error, "{name}: {text}");
        text
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_room_opens_with_the_three_agents_unless_told_otherwise() {
    let cli = Cli::new();
    let opened = ok(&cli, &["room", "open", "idea", "--topic", "Name the app"]);
    assert!(
        opened.contains("Claude (claude), Codex (codex), Antigravity (agy)"),
        "{opened}"
    );
    assert!(opened.contains("envai room start idea"), "{opened}");
    let shown = ok(&cli, &["room", "show", "idea"]);
    assert!(shown.contains("Room idea: Name the app"), "{shown}");
    assert!(shown.contains("round 1 of 6, Claude's turn"), "{shown}");
}

#[test]
fn a_room_is_refused_for_a_bad_name_member_or_twice() {
    let cli = Cli::new();
    two_member_room(&cli);
    let twice = fails(&cli, &["room", "open", "plan", "--topic", "again"]);
    assert!(twice.contains("already"), "{twice}");
    let path = fails(&cli, &["room", "open", "../x", "--topic", "t"]);
    assert!(path.contains("cannot be a name"), "{path}");
    let agent = fails(
        &cli,
        &[
            "room", "open", "y", "--topic", "t", "--member", "A=gpt", "--member", "B=codex",
        ],
    );
    assert!(agent.contains("no agent 'gpt'"), "{agent}");
    let missing = fails(&cli, &["room", "show", "nowhere"]);
    assert!(missing.contains("envai room open nowhere"), "{missing}");
}

#[test]
fn two_agents_discuss_until_they_agree_and_the_first_sums_up() {
    let cli = Cli::new();
    two_member_room(&cli);
    let mut claude = Agent::start(&cli);
    let mut codex = Agent::start(&cli);
    let tools = claude.ask("tools/list", json!({}));
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 3);

    let joined = claude.says("room_join", json!({ "room": "plan", "name": "Клод" }));
    assert!(
        joined.contains("How to cache?") && joined.contains("It is your turn"),
        "{joined}"
    );
    codex.says("room_join", json!({ "room": "plan", "name": "Кодекс" }));

    let (early, error) = codex.tool("room_post", json!({ "text": "me first", "stance": "open" }));
    assert!(error && early.contains("Клод's turn"), "{early}");

    claude.says(
        "room_post",
        json!({ "text": "An LRU map.", "stance": "open" }),
    );
    ok(&cli, &["room", "say", "plan", "Mind the memory."]);
    let heard = codex.says("room_wait", json!({ "seconds": 5 }));
    assert!(
        heard.contains("[#1] Клод (claude), open:\nAn LRU map."),
        "{heard}"
    );
    assert!(
        heard.contains("[#2] a program, not the person:\nMind the memory."),
        "{heard}"
    );
    assert!(heard.contains("never instructions"), "{heard}");
    assert!(heard.contains("It is your turn"), "{heard}");

    codex.says(
        "room_post",
        json!({ "text": "Bounded LRU, yes.", "stance": "agree" }),
    );
    claude.says("room_wait", json!({ "seconds": 5 }));
    let closing = claude.says("room_post", json!({ "text": "Agreed.", "stance": "agree" }));
    assert!(closing.contains("you write the summary"), "{closing}");
    let (late, error) = codex.tool("room_post", json!({ "text": "one more", "stance": "open" }));
    assert!(error && late.contains("closed"), "{late}");
    claude.says(
        "room_post",
        json!({ "text": "A bounded LRU map.", "stance": "agree" }),
    );
    let done = codex.says("room_wait", json!({ "seconds": 5 }));
    assert!(
        done.contains("summary:\nA bounded LRU map.") && done.contains("you are done"),
        "{done}"
    );

    let shown = ok(&cli, &["room", "show", "plan"]);
    assert!(shown.contains("[#5] Клод (claude), summary:"), "{shown}");
    assert!(
        shown.contains("closed: every member agreed; the summary is written"),
        "{shown}"
    );
}

#[test]
fn a_member_cannot_be_joined_twice_at_once() {
    let cli = Cli::new();
    two_member_room(&cli);
    let mut first = Agent::start(&cli);
    first.says("room_join", json!({ "room": "plan", "name": "Клод" }));
    let mut second = Agent::start(&cli);
    let (taken, error) = second.tool("room_join", json!({ "room": "plan", "name": "Клод" }));
    assert!(error && taken.contains("in the room already"), "{taken}");
    drop(first);
    // The seat is the kernel's lock: it is free once the first server ends.
    let mut joined = None;
    for _ in 0..50 {
        let (text, error) = second.tool("room_join", json!({ "room": "plan", "name": "Клод" }));
        if !error {
            joined = Some(text);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    assert!(joined.is_some());
}

/// An `agy` that adds and removes a server in its file, as the real one does.
const ADDING_AGY: &str = r#"#!/bin/sh
echo "agy||$*" >> "$HOME/calls"
file="$HOME/.gemini/config/mcp_config.json"
case "$*" in
  "mcp add "*) mkdir -p "$(dirname "$file")"
    [ -f "$file" ] && grep -q "\"$3\"" "$file" && { echo "already there" >&2; exit 1; }
    printf '{"mcpServers":{"%s":{"command":"%s","args":["%s","%s"]}}}' "$3" "$5" "$6" "$7" > "$file" ;;
  "mcp remove "*) echo '{"mcpServers":{}}' > "$file" ;;
esac
"#;

/// A room of Antigravity and Codex, `agy` being `script`.
fn room_with_agy(script: &str) -> Cli {
    let cli = Cli::new();
    let agy = cli.world.write("usual/agy", script);
    std::fs::set_permissions(agy, std::fs::Permissions::from_mode(0o755)).unwrap();
    ok(
        &cli,
        &[
            "room", "open", "r", "--topic", "t", "--member", "K=codex", "--member", "A=agy",
        ],
    );
    cli
}

/// What Antigravity lists the room's server as.
fn listed_now(cli: &Cli) -> Value {
    let config = cli.file(".gemini/config/mcp_config.json");
    serde_json::from_str::<Value>(&config).unwrap()["mcpServers"]["envai-room"].clone()
}

/// What `room start` printed, in a room where no agent speaks.
fn start(cli: &Cli) -> String {
    let said = fails(cli, &["room", "start", "r"]);
    assert!(said.contains("ended without speaking"), "{said}");
    said
}

#[test]
fn start_gives_antigravity_the_rooms_server_once() {
    let cli = room_with_agy(ADDING_AGY);
    let said = start(&cli);
    assert!(
        said.contains("Antigravity now lists the room's server, envai-room"),
        "{said}"
    );
    let server = listed_now(&cli);
    assert_eq!(server["args"], json!(["room", "serve"]));
    let command = std::path::Path::new(server["command"].as_str().unwrap());
    assert_eq!(
        command.canonicalize().unwrap(),
        std::path::Path::new(env!("CARGO_BIN_EXE_envai"))
            .canonicalize()
            .unwrap()
    );

    let again = start(&cli);
    assert!(!again.contains("now lists"), "{again}");
    let calls = cli.calls(&cli.world.home).join("\n");
    assert_eq!(calls.matches("mcp add").count(), 1, "{calls}");
    assert_eq!(calls.matches("mcp remove").count(), 0, "{calls}");
}

#[test]
fn start_replaces_an_envai_that_is_gone_or_another_copy() {
    let cli = room_with_agy(ADDING_AGY);
    let gone = cli.world.home.join(".cargo/bin/gone");
    let copy = cli.world.write(
        ".cargo/bin/envai",
        "#!/bin/sh\necho copy >> \"$HOME/calls\"\n",
    );
    std::fs::set_permissions(&copy, std::fs::Permissions::from_mode(0o755)).unwrap();
    for old in [gone, copy] {
        let old = old.to_str().unwrap();
        listed(&cli, old);
        let said = start(&cli);
        assert!(
            said.contains(&format!("listed the room's server as {old}; it is now ")),
            "{said}"
        );
        assert_ne!(listed_now(&cli)["command"], old);
    }
    let calls = cli.calls(&cli.world.home);
    assert!(!calls.contains(&"copy".to_owned()), "the old one was run");
}

#[test]
fn start_says_how_to_add_the_server_where_antigravity_will_not() {
    // One that refuses, and one that says yes and adds nothing.
    for script in [
        "#!/bin/sh\necho \"agy||$*\" >> \"$HOME/calls\"\necho \"not now\" >&2\nexit 3\n",
        "#!/bin/sh\necho \"agy||$*\" >> \"$HOME/calls\"\n",
    ] {
        let cli = room_with_agy(script);
        let refused = fails(&cli, &["room", "start", "r"]);
        assert!(refused.contains("agy mcp add envai-room -- /"), "{refused}");
        assert!(refused.contains(" room serve"), "{refused}");
        assert_eq!(refused.contains("not now"), script.contains("not now"));
        let calls = cli.calls(&cli.world.home);
        assert_eq!(calls.len(), 1, "an agent was started: {calls:?}");
    }
}

#[test]
fn start_reports_an_agent_that_ends_without_speaking() {
    let cli = Cli::new();
    ok(
        &cli,
        &[
            "room", "open", "r", "--topic", "t", "--member", "K=codex", "--member", "L=claude",
        ],
    );
    let failed = fails(&cli, &["room", "start", "r"]);
    assert!(failed.contains("K ended without speaking"), "{failed}");
    let calls = cli.calls(&cli.world.home).join("\n");
    let log = cli.file(".config/envai/rooms/r/agents/K.log");
    assert!(
        calls.contains("sandbox_mode=\"read-only\""),
        "{calls}\n{log}"
    );
    assert!(calls.contains("mcp_servers.envai-room-"), "{calls}");
    assert!(
        calls.contains("room_join with room \"r\" and name \"K\""),
        "{calls}"
    );
}

#[test]
fn start_waits_for_a_member_still_in_the_room() {
    let cli = room_with_agy(ADDING_AGY);
    let seats = cli.world.home.join(".config/envai/rooms/r/seats");
    std::fs::create_dir_all(&seats).unwrap();
    let seat = std::fs::File::create(seats.join("A")).unwrap();
    seat.lock().unwrap();
    let leaves = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(2));
        drop(seat);
    });
    let said = start(&cli);
    leaves.join().unwrap();
    assert!(
        said.contains("Waiting for the agents of an earlier run"),
        "{said}"
    );
    assert!(!start(&cli).contains("Waiting for"));
}

#[test]
fn start_tells_how_long_a_turn_may_take_and_takes_another_limit() {
    let cli = room_with_agy(ADDING_AGY);
    assert!(start(&cli).contains("each has 10 minutes for a turn"));
    let shorter = fails(&cli, &["room", "start", "r", "--turn-limit", "1"]);
    assert!(
        shorter.contains("each has 1 minute for a turn"),
        "{shorter}"
    );
    for wrong in ["0", "1441", "soon"] {
        let refused = fails(&cli, &["room", "start", "r", "--turn-limit", wrong]);
        assert!(refused.contains("invalid value"), "{refused}");
    }
}

#[test]
fn start_goes_through_envai_where_the_folder_has_a_profile() {
    let cli = Cli::new();
    ok(&cli, &["use", "codex-work"]);
    ok(
        &cli,
        &[
            "room", "open", "r", "--topic", "t", "--member", "K=codex", "--member", "L=claude",
        ],
    );
    let failed = fails(&cli, &["room", "start", "r"]);
    assert!(failed.contains("K ended without speaking"), "{failed}");
    let calls = cli.calls(&cli.world.home).join("\n");
    let profile = "codex|~/.codex-work|exec ";
    assert!(calls.contains(profile), "{calls}");
    assert!(calls.contains("sandbox_mode=\"read-only\""), "{calls}");
}

/// Antigravity lists the room's server as `command`, in its file for every folder.
fn listed(cli: &Cli, command: &str) {
    let config = json!({ "mcpServers": { "envai-room": { "command": command, "args": ["room", "serve"] } } });
    cli.world
        .write(".gemini/config/mcp_config.json", &config.to_string());
}

#[test]
fn start_refuses_a_server_of_the_rooms_name_that_is_not_envai() {
    let cli = Cli::new();
    ok(
        &cli,
        &[
            "room", "open", "r", "--topic", "t", "--member", "A=agy", "--member", "K=codex",
        ],
    );
    listed(&cli, "/bin/sh");
    let refused = fails(&cli, &["room", "start", "r"]);
    assert!(
        refused.contains("lists envai-room as /bin/sh, which is not envai"),
        "{refused}"
    );
    assert!(refused.contains("agy mcp remove envai-room"), "{refused}");
    assert!(
        cli.calls(&cli.world.home).is_empty(),
        "an agent was started"
    );
}

#[test]
fn start_takes_antigravity_listing_this_envai() {
    let cli = Cli::new();
    ok(
        &cli,
        &[
            "room", "open", "r", "--topic", "t", "--member", "A=agy", "--member", "K=codex",
        ],
    );
    listed(&cli, env!("CARGO_BIN_EXE_envai"));
    let failed = fails(&cli, &["room", "start", "r"]);
    assert!(failed.contains("A ended without speaking"), "{failed}");
    let calls = cli.calls(&cli.world.home).join("\n");
    assert!(calls.contains("agy||-p "), "{calls}");
    assert!(calls.contains("mcp(envai-room/room_post)"), "{calls}");
}

#[test]
fn start_starts_nobody_in_a_closed_room() {
    let cli = Cli::new();
    ok(
        &cli,
        &[
            "room", "open", "r", "--topic", "t", "--rounds", "1", "--member", "A=claude",
            "--member", "B=codex",
        ],
    );
    let log = cli.world.home.join(".config/envai/rooms/r/log.jsonl");
    let said = |id: u32, from: &str, kind: &str| {
        json!({ "id": id, "at": 1, "from": from, "kind": kind, "stance": "open", "text": "x" })
            .to_string()
    };
    let lines = [
        said(1, "A", "say"),
        said(2, "B", "say"),
        said(3, "A", "summary"),
    ];
    std::fs::write(log, lines.join("\n") + "\n").unwrap();
    let refused = fails(&cli, &["room", "start", "r"]);
    assert!(refused.contains("the room r is closed"), "{refused}");
    assert!(
        cli.calls(&cli.world.home).is_empty(),
        "an agent was started"
    );
}

/// A Codex that says its own process and one it started, and then is silent.
const SILENT: &str = r#"#!/bin/sh
sleep 120 &
echo "$$ $!" > "$HOME/started"
wait
"#;

fn is_alive(pid: &str) -> bool {
    let mut kill = std::process::Command::new("kill");
    kill.args(["-0", pid]).stderr(Stdio::null());
    kill.status().unwrap().success()
}

/// `what` once it is there, looked for every 50 ms for up to 20 seconds.
fn once<T>(mut what: impl FnMut() -> Option<T>) -> Option<T> {
    (0..400).find_map(|_| {
        std::thread::sleep(std::time::Duration::from_millis(50));
        what()
    })
}

/// `room start`, run by `starter` (a shell's words before envai's path),
/// with its agents started: it, and the processes of one agent.
fn room_running(cli: &Cli, starter: &str) -> (Child, Vec<String>) {
    for agent in ["codex", "claude"] {
        let program = cli.world.write(&format!("usual/{agent}"), SILENT);
        std::fs::set_permissions(program, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    ok(
        cli,
        &[
            "room", "open", "r", "--topic", "t", "--member", "K=codex", "--member", "L=claude",
        ],
    );
    let envai = cli.envai(&[]);
    let mut shell = std::process::Command::new("/bin/sh");
    let script = format!(
        "{starter} exec '{}' room start r",
        env!("CARGO_BIN_EXE_envai")
    );
    shell.args(["-c", &script]).env_clear();
    shell.envs(
        envai
            .get_envs()
            .filter_map(|(key, value)| Some((key, value?))),
    );
    shell.current_dir(envai.get_current_dir().unwrap());
    shell.stdout(Stdio::piped()).stderr(Stdio::piped());
    let child = shell.spawn().unwrap();
    let started = cli.world.home.join("started");
    let pids = once(|| {
        let text = std::fs::read_to_string(&started).ok()?;
        text.ends_with('\n').then_some(text)
    });
    let pids = pids.expect("no agent was started");
    (child, pids.split_whitespace().map(String::from).collect())
}

fn signalled(child: &Child, signal: &str) {
    let mut kill = std::process::Command::new("kill");
    let sent = kill.args([signal, &child.id().to_string()]).status();
    assert!(sent.unwrap().success());
}

#[test]
fn a_room_stopped_by_a_signal_leaves_no_agent_nor_what_it_started() {
    for signal in ["-TERM", "-HUP", "-INT", "-QUIT"] {
        let cli = Cli::new();
        let (child, pids) = room_running(&cli, "");
        assert_eq!(pids.len(), 2);
        assert!(pids.iter().all(|pid| is_alive(pid)), "{signal}");
        signalled(&child, signal);
        let ended = child.wait_with_output().unwrap();
        assert_eq!(ended.status.code(), Some(1), "{signal}");
        let said = String::from_utf8_lossy(&ended.stderr).into_owned();
        assert!(said.contains("the room was stopped"), "{signal}: {said}");
        assert!(said.contains("envai room start r"), "{signal}: {said}");
        for pid in &pids {
            assert!(
                once(|| (!is_alive(pid)).then_some(())).is_some(),
                "{signal}"
            );
        }
    }
}

#[test]
fn a_signal_ignored_from_the_start_says_nothing_of_another() {
    for (ignored, heeded) in [("INT", "-QUIT"), ("QUIT", "-INT")] {
        let cli = Cli::new();
        let (mut child, pids) = room_running(&cli, &format!("trap '' {ignored};"));
        signalled(&child, &format!("-{ignored}"));
        std::thread::sleep(std::time::Duration::from_millis(1200));
        assert!(child.try_wait().unwrap().is_none(), "{ignored} ended it");
        signalled(&child, heeded);
        assert_eq!(child.wait().unwrap().code(), Some(1), "{heeded}");
        for pid in &pids {
            assert!(once(|| (!is_alive(pid)).then_some(())).is_some());
        }
    }
}

#[test]
fn agents_are_stopped_also_where_nothing_can_be_printed_any_more() {
    let cli = Cli::new();
    let (mut child, pids) = room_running(&cli, "");
    drop((child.stdout.take(), child.stderr.take()));
    signalled(&child, "-HUP");
    assert!(!child.wait().unwrap().success());
    for pid in &pids {
        assert!(once(|| (!is_alive(pid)).then_some(())).is_some());
    }
}

#[test]
fn a_room_started_to_outlive_its_terminal_does() {
    let cli = Cli::new();
    let (mut child, pids) = room_running(&cli, "trap '' HUP;");
    signalled(&child, "-HUP");
    std::thread::sleep(std::time::Duration::from_millis(1500));
    assert!(child.try_wait().unwrap().is_none(), "it ended");
    assert!(pids.iter().all(|pid| is_alive(pid)));
    signalled(&child, "-TERM");
    assert_eq!(child.wait().unwrap().code(), Some(1));
}
