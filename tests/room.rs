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
    assert!(
        shown.contains("Room idea · 5 min a turn: Name the app"),
        "{shown}"
    );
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
    open_with_agy(&cli, "r");
    cli
}

fn open_with_agy(cli: &Cli, name: &str) {
    ok(
        cli,
        &[
            "room", "open", name, "--topic", "t", "--member", "K=codex", "--member", "A=agy",
        ],
    );
}

/// What Antigravity lists the room's server as.
fn listed_now(cli: &Cli) -> Value {
    let config = cli.file(".gemini/config/mcp_config.json");
    serde_json::from_str::<Value>(&config).unwrap()["mcpServers"]["envai-room"].clone()
}

/// What `room start` printed, in a room where no agent speaks.
fn start(cli: &Cli, name: &str) -> String {
    let said = ok(cli, &["room", "start", name]);
    assert!(said.contains("ended without speaking"), "{said}");
    said
}

#[test]
fn start_gives_antigravity_the_rooms_server_once() {
    let cli = room_with_agy(ADDING_AGY);
    let said = start(&cli, "r");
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

    open_with_agy(&cli, "again");
    let again = start(&cli, "again");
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
    open_with_agy(&cli, "copy");
    for (old, name) in [(gone, "r"), (copy, "copy")] {
        let old = old.to_str().unwrap();
        listed(&cli, old);
        let said = start(&cli, name);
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
    let shown = start(&cli, "r");
    assert!(
        shown.contains("K dropped: ended without speaking"),
        "{shown}"
    );
    let calls = cli.calls(&cli.world.home).join("\n");
    let history = ok(&cli, &["room", "show", "r"]);
    assert!(
        history.contains("K dropped: ended without speaking (exit status: 0)"),
        "{history}"
    );
    assert!(
        history.contains("too few members were left; nobody left to write the summary"),
        "{history}"
    );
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
    let said = start(&cli, "r");
    leaves.join().unwrap();
    assert!(
        said.contains("Waiting for the agents of an earlier run"),
        "{said}"
    );
    open_with_agy(&cli, "again");
    assert!(!start(&cli, "again").contains("Waiting for"));
}

#[test]
fn start_tells_how_long_a_turn_may_take_and_takes_another_limit() {
    let cli = room_with_agy(ADDING_AGY);
    assert!(start(&cli, "r").contains("each has 5 minutes for a turn"));
    open_with_agy(&cli, "short");
    let shorter = ok(&cli, &["room", "start", "short", "--turn-limit", "1"]);
    assert!(
        shorter.contains("each has 1 minute for a turn"),
        "{shorter}"
    );
    assert!(
        cli.calls(&cli.world.home)
            .join("\n")
            .contains("You have 1 minute per turn")
    );
    assert!(ok(&cli, &["room", "show", "short"]).contains("5 min a turn"));
}

#[test]
fn an_opened_room_counts_its_rounds_in_words() {
    let cli = Cli::new();
    let one = ok(
        &cli,
        &["room", "open", "one", "--topic", "t", "--rounds", "1"],
    );
    assert!(one.contains(", 1 round at most, 5 min a turn."), "{one}");
    let two = ok(
        &cli,
        &["room", "open", "two", "--topic", "t", "--rounds", "2"],
    );
    assert!(two.contains(", 2 rounds at most, 5 min a turn."), "{two}");
}

#[test]
fn room_turn_limits_apply_to_open_start_and_the_stored_setup() {
    let cli = Cli::new();
    for wrong in ["0", "21", "-1", "soon"] {
        for args in [
            vec!["room", "open", "bad", "--topic", "t", "--turn-limit", wrong],
            vec!["room", "start", "bad", "--turn-limit", wrong],
        ] {
            let refused = fails(&cli, &args);
            assert!(refused.contains("1 to 20 minutes"), "{refused}");
        }
    }
    for n in ["1", "20"] {
        let opened = ok(
            &cli,
            &[
                "room",
                "open",
                n,
                "--topic",
                "t",
                "--member",
                "A=claude",
                "--member",
                "B=codex",
                "--turn-limit",
                n,
            ],
        );
        assert!(
            opened.contains(&format!(", 6 rounds at most, {n} min a turn.")),
            "{opened}"
        );
        let header = format!("{n} min a turn");
        assert!(ok(&cli, &["room", "show", n]).contains(&header));
        assert!(
            ok(&cli, &["room", "list"])
                .lines()
                .any(|l| l.starts_with(n) && l.contains(&header))
        );
    }
    let own = start(&cli, "20");
    assert!(own.contains("each has 20 minutes for a turn"), "{own}");
    assert!(
        cli.calls(&cli.world.home)
            .join("\n")
            .contains("You have 20 minutes per turn")
    );
    let run = ok(&cli, &["room", "start", "1", "--turn-limit", "20"]);
    assert!(
        run.contains("each has 20 minutes for a turn") && run.contains("Room 1 · 20 min a turn"),
        "{run}"
    );
    assert!(ok(&cli, &["room", "show", "1"]).contains("Room 1 · 1 min a turn"));
    let file = cli.world.home.join(".config/envai/rooms/1/room.json");
    let mut setup: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    assert_eq!(
        setup.as_object_mut().unwrap().remove("turn_limit"),
        Some(json!(1))
    );
    std::fs::write(&file, setup.to_string()).unwrap();
    assert!(ok(&cli, &["room", "show", "1"]).contains("5 min a turn"));
    for invalid in [0, 21, -1] {
        setup["turn_limit"] = json!(invalid);
        std::fs::write(&file, setup.to_string()).unwrap();
        assert!(fails(&cli, &["room", "show", "1"]).contains("1 to 20 minutes"));
    }
    let help = ok(&cli, &["room", "start", "--help"]);
    assert!(help.contains("use the room's limit"), "{help}");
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
    let shown = start(&cli, "r");
    assert!(
        shown.contains("K dropped: ended without speaking"),
        "{shown}"
    );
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
    let shown = start(&cli, "r");
    assert!(
        shown.contains("A dropped: ended without speaking"),
        "{shown}"
    );
    let calls = cli.calls(&cli.world.home).join("\n");
    assert!(calls.contains("agy||-p "), "{calls}");
    assert!(calls.contains("mcp(envai-room/room_post)"), "{calls}");
}

#[test]
fn restarting_skips_the_dropped_agent_even_for_server_checks() {
    let cli = Cli::new();
    ok(
        &cli,
        &[
            "room", "open", "r", "--topic", "t", "--member", "A=agy", "--member", "K=codex",
            "--member", "L=claude",
        ],
    );
    let log = cli.world.home.join(".config/envai/rooms/r/log.jsonl");
    let dropped = json!({ "id": 1, "at": 1, "from": "A", "kind": "dropped", "text": "timeout" });
    std::fs::write(log, format!("{dropped}\n")).unwrap();
    listed(&cli, "/bin/sh");
    let shown = start(&cli, "r");
    assert!(shown.contains("Started K, L in"), "{shown}");
    assert!(shown.contains("A dropped: timeout"), "{shown}");
    assert!(shown.contains("L writes the summary"), "{shown}");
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

/// Both stand-ins report readiness separately. Neither can finish on its
/// own while a loaded test runner is getting ready to send a signal.
const SILENT: &str = r#"#!/bin/sh
(while :; do sleep 10; done) &
child=$!
echo "$$ $child" > "$HOME/started-${0##*/}"
wait "$child"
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
/// after both agents have reported their own and their child’s PID.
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
    let mut pids = Vec::new();
    for agent in ["codex", "claude"] {
        let started = cli.world.home.join(format!("started-{agent}"));
        let text = once(|| {
            let text = std::fs::read_to_string(&started).ok()?;
            text.ends_with('\n').then_some(text)
        })
        .expect("agent did not report its child");
        pids.extend(text.split_whitespace().map(String::from));
    }
    (child, pids)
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
        let (mut child, pids) = room_running(&cli, "");
        assert_eq!(pids.len(), 4);
        assert!(pids.iter().all(|pid| is_alive(pid)), "{signal}");
        signalled(&child, signal);
        if once(|| child.try_wait().unwrap()).is_none() {
            signalled(&child, "-TERM");
            let _ = child.wait();
            panic!("room ignored {signal}");
        }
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

#[test]
fn no_rooms_and_unreadable_rooms_are_told_apart() {
    let cli = Cli::new();
    let none = cli.envai(&["room", "list"]).output().unwrap();
    assert!(none.status.success() && none.stdout.is_empty());
    let said = String::from_utf8_lossy(&none.stderr).into_owned();
    assert!(said.contains("No rooms yet"), "{said}");
    let rooms = cli.world.home.join(".config/envai/rooms");
    std::fs::create_dir_all(rooms.parent().unwrap()).unwrap();
    std::fs::write(&rooms, "").unwrap();
    let refused = fails(&cli, &["room", "list"]);
    assert!(
        refused.contains("cannot read") && refused.contains("envai/rooms"),
        "{refused}"
    );
    assert!(!refused.contains("No rooms yet"), "{refused}");
}

#[test]
fn room_list_orders_activity_and_keeps_one_safe_line_per_room() {
    let cli = Cli::new();
    let codes = "\x1b]52;c;aGk=\x07\x1b[2J\u{009b}\u{202e}";
    for name in ["a-closed", "b-due", "z", "y-quiet"] {
        ok(
            &cli,
            &[
                "room", "open", name, "--topic", "Title", "--member", "A=claude", "--member",
                "B=codex",
            ],
        );
        let log = cli
            .world
            .home
            .join(format!(".config/envai/rooms/{name}/log.jsonl"));
        // The writer strips bidi controls. Exercise the reader with all of them.
        let setup = log.with_file_name("room.json");
        let mut raw: Value = serde_json::from_slice(&std::fs::read(&setup).unwrap()).unwrap();
        if name == "z" {
            raw["topic"] = json!(format!(
                "{codes} followedbyaverylongunbrokenwordthatwillnotfit\nsecond line"
            ));
        }
        std::fs::write(setup, raw.to_string()).unwrap();
        let line = |id: u64, kind: &str, from: &str| {
            json!({"id":id,"from":from,"at":10,"kind":kind,"text":"text"}).to_string() + "\n"
        };
        let entries = match name {
            "a-closed" => line(1, "dropped", "A") + &line(2, "summary", "B"),
            "b-due" => line(1, "dropped", "A"),
            "z" => line(1, "human", codes),
            _ => continue,
        };
        std::fs::write(log, entries).unwrap();
    }
    let listing = ok(&cli, &["room", "list"]);
    let rows = listing.lines().collect::<Vec<_>>();
    assert_eq!(rows.len(), 4, "{listing}");
    for (line, name) in rows.iter().zip(["z", "y-quiet", "b-due", "a-closed"]) {
        assert!(
            line.starts_with(name)
                && console::measure_text_width(line) <= 80
                && !line.ends_with("  …"),
            "{line}"
        );
    }
    assert!(
        rows[0].contains("waiting on A · round 1  5 min a turn")
            && rows[0].contains(" ago")
            && rows[0].ends_with("�]52;c;aGk=��[2J��…"),
        "{listing}"
    );
    assert!(rows[1].contains("no messages"));
    assert!(rows[2].contains("summary owed by B  A (dropped), B"));
    assert!(rows[3].contains("too few left  A (dropped), B"));
    assert!(!listing.contains(['\x1b', '\x07', '\u{009b}', '\u{202e}']));
    assert!(ok(&cli, &["room", "--help"]).contains("List rooms"));
}
