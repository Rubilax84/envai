//! The room as an MCP server on standard input and output (JSON-RPC 2.0, one
//! message a line), which Claude, Codex and Antigravity all start alike. It
//! has four tools, and nothing it is sent reaches anything but the room.

use std::io::{BufRead, Write};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use super::entry::Stance;
use super::guest::{Guest, MOST_WAIT};
use crate::core::lines::Lines;

/// The name agents list the server under.
pub const SERVER: &str = "envai-room";
/// Its tools, by name.
pub const TOOLS: [&str; 4] = ["room_join", "room_wait", "room_post", "room_read"];
/// What is answered when the client names no protocol version.
const PROTOCOL: &str = "2025-06-18";
/// The longest request line answered; a longer one is refused.
const MOST_LINE: usize = 64 * 1024;
const TOO_LONG: &str = "the request is too long";

const INSTRUCTIONS: &str = "A room where several agents discuss one topic in turns. Call \
room_join with the room and the name you were given, then follow what each answer says to \
do next: room_wait for your turn, room_post on it, until you are told you are done. \
room_read shows again what was said, if you need it.";

/// Answers requests from `input` on `output` until the input ends.
pub fn serve(guest: &mut Guest, input: impl BufRead, mut output: impl Write) -> Result<()> {
    let mut lines = Lines::of(input);
    while let Some(line) = lines.read().context("cannot read a request")? {
        let answer = match line.said {
            Some(said) => answered(guest, said)?,
            // Whose it is, is somewhere in what was not kept.
            None => Some(failure(Value::Null, -32600, TOO_LONG)),
        };
        if let Some(answer) = answer {
            serde_json::to_writer(&mut output, &answer)?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

fn answered(guest: &mut Guest, said: &[u8]) -> Result<Option<Value>> {
    let line = std::str::from_utf8(said).context("cannot read a request")?;
    Ok(match line.trim().is_empty() {
        true => None,
        false => answer(guest, line),
    })
}

/// The answer to one line, or none for a notification.
pub fn answer(guest: &mut Guest, line: &str) -> Option<Value> {
    let Ok(request) = serde_json::from_str::<Value>(line) else {
        return Some(failure(Value::Null, -32700, "the request is not JSON"));
    };
    if !request.is_object() {
        return Some(failure(Value::Null, -32600, "the request is not an object"));
    }
    let id = request.get("id").cloned()?;
    // Told under its own id, or the one who asked would wait on.
    if line.len() > MOST_LINE {
        return Some(failure(id, -32600, TOO_LONG));
    }
    let method = request["method"].as_str().unwrap_or_default();
    let params = &request["params"];
    let result = match method {
        "initialize" => initialized(params),
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => called(guest, params),
        _ => return Some(failure(id, -32601, &format!("no method {method}"))),
    };
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn failure(id: Value, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn initialized(params: &Value) -> Value {
    let version = params["protocolVersion"].as_str().unwrap_or(PROTOCOL);
    json!({
        "protocolVersion": version,
        "capabilities": { "tools": {} },
        "serverInfo": { "name": SERVER, "version": env!("CARGO_PKG_VERSION") },
        "instructions": INSTRUCTIONS,
    })
}

fn tools() -> Value {
    json!([
        {
            "name": "room_join",
            "description": "Join a room as the member you were named. Tells the topic, the rules, everything said so far and whose turn it is.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "room": { "type": "string", "description": "The room's name" },
                    "name": { "type": "string", "description": "Your name in the room" }
                },
                "required": ["room", "name"]
            }
        },
        {
            "name": "room_wait",
            "description": "Wait for your turn or for the room to close, up to the given seconds (at most 50). Tells what the others said meanwhile and what to do next.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "seconds": { "type": "integer", "minimum": 1, "maximum": 50, "description": "How long to wait at most; 45 if left out" }
                }
            }
        },
        {
            "name": "room_post",
            "description": "Say your turn, or, once the room is closed, the summary you were asked to write.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "text": { "type": "string", "description": "What you say, in English: concrete and constructive, no filler" },
                    "stance": { "type": "string", "enum": ["agree", "amend", "object", "open"], "description": "agree: you would settle on what the room has come to as it is, and add nothing to it; amend: you would settle on it with the change you say now, which the others then weigh; object: you hold something against it; open: still exploring" }
                },
                "required": ["text", "stance"]
            }
        },
        {
            "name": "room_read",
            "description": "Read again what was said, whole entries from the number you give, up to 16 KB at a time. It takes no turn. In a review it also reads the earlier rooms.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "from": { "type": "integer", "minimum": 1, "description": "The number of the first entry, 1 for the beginning" },
                    "room": { "type": "string", "description": "An earlier room of this review; your own room if left out" }
                },
                "required": ["from"]
            }
        }
    ])
}

fn called(guest: &mut Guest, params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or_default();
    let args = &params["arguments"];
    let done = match name {
        "room_join" => text_of(args, "room").and_then(|room| {
            let name = text_of(args, "name")?;
            guest.join(room, name)
        }),
        "room_wait" => guest.wait(waited(args)),
        "room_post" => text_of(args, "stance")
            .and_then(Stance::parse)
            .and_then(|stance| guest.post(text_of(args, "text")?, stance)),
        "room_read" => entry_number(args).and_then(|from| guest.read(from, earlier_room(args)?)),
        _ => Err(anyhow::anyhow!("no tool {name}")),
    };
    match done {
        Ok(text) => json!({ "content": [{ "type": "text", "text": text }], "isError": false }),
        Err(error) => json!({
            "content": [{ "type": "text", "text": format!("{error:#}") }],
            "isError": true
        }),
    }
}

fn text_of<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    match args[key].as_str() {
        Some(text) => Ok(text),
        None => bail!("{key} is missing"),
    }
}

fn entry_number(args: &Value) -> Result<u64> {
    let from = args["from"].as_u64();
    from.context("from is missing: the number of the first entry to read, 1 for the beginning")
}

fn earlier_room(args: &Value) -> Result<Option<&str>> {
    match &args["room"] {
        Value::Null => Ok(None),
        _ => text_of(args, "room").map(Some),
    }
}

fn waited(args: &Value) -> Duration {
    const USUAL: u64 = 45;
    let seconds = args["seconds"].as_u64().unwrap_or(USUAL).max(1);
    Duration::from_secs(seconds).min(MOST_WAIT)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::agent::AgentKind;
    use crate::core::room::entry::{Member, Setup};
    use crate::core::room::store::Rooms;

    fn guest(dir: &std::path::Path) -> Guest {
        let member = |name: &str| Member {
            name: name.into(),
            agent: AgentKind::Codex,
        };
        let setup = Setup {
            turn_limit: 5,
            review: None,
            topic: "t".into(),
            members: vec![member("a"), member("b")],
            rounds: 2,
        };
        let rooms = Rooms::at(dir.into());
        rooms.open_new("r", setup).unwrap();
        Guest::new(rooms)
    }

    fn call(guest: &mut Guest, tool: &str, args: Value) -> Value {
        let request = json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call",
            "params": { "name": tool, "arguments": args } });
        answer(guest, &request.to_string()).unwrap()["result"].clone()
    }

    #[test]
    fn it_introduces_itself_with_the_clients_version() {
        let dir = tempfile::tempdir().unwrap();
        let mut guest = guest(dir.path());
        let asked = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#;
        let said = answer(&mut guest, asked).unwrap();
        assert_eq!(said["id"], 1);
        assert_eq!(said["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(said["result"]["serverInfo"]["name"], SERVER);
        let unnamed = r#"{"jsonrpc":"2.0","id":2,"method":"initialize","params":{}}"#;
        assert_eq!(
            answer(&mut guest, unnamed).unwrap()["result"]["protocolVersion"],
            PROTOCOL
        );
    }

    #[test]
    fn notifications_get_no_answer_and_unknown_methods_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let mut guest = guest(dir.path());
        let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert!(answer(&mut guest, note).is_none());
        let unknown = r#"{"jsonrpc":"2.0","id":"x","method":"resources/list"}"#;
        let said = answer(&mut guest, unknown).unwrap();
        assert_eq!(
            (said["id"].clone(), said["error"]["code"].clone()),
            (json!("x"), json!(-32601))
        );
        let ping = r#"{"jsonrpc":"2.0","id":3,"method":"ping"}"#;
        assert_eq!(answer(&mut guest, ping).unwrap()["result"], json!({}));
    }

    #[test]
    fn broken_and_oversized_lines_are_refused() {
        let dir = tempfile::tempdir().unwrap();
        let mut guest = guest(dir.path());
        assert_eq!(
            answer(&mut guest, "{nope").unwrap()["error"]["code"],
            -32700
        );
        let of = |head: &str, length: usize| {
            let end = r#""}"#;
            format!("{head}{}{end}", "a".repeat(length - head.len() - end.len()))
        };
        let asked = r#"{"id":"x7","method":"ping","x":""#;
        let long = answer(&mut guest, &of(asked, MOST_LINE + 1)).unwrap();
        assert_eq!(
            (&long["id"], &long["error"]["code"]),
            (&json!("x7"), &json!(-32600))
        );
        let fits = answer(&mut guest, &of(asked, MOST_LINE)).unwrap();
        assert_eq!(fits["result"], json!({}));
        let note = of(r#"{"method":"note","x":""#, MOST_LINE + 1);
        assert!(answer(&mut guest, &note).is_none(), "nobody waits for it");
        let cut = &of(asked, MOST_LINE + 9)[..MOST_LINE + 1];
        let cut = answer(&mut guest, cut).unwrap();
        assert_eq!(
            (&cut["id"], &cut["error"]["code"]),
            (&Value::Null, &json!(-32700))
        );
        let several = answer(&mut guest, r#"[{"id":1,"method":"ping"}]"#).unwrap();
        assert_eq!(
            (&several["id"], &several["error"]["code"]),
            (&Value::Null, &json!(-32600))
        );
    }

    #[test]
    fn it_lists_its_four_tools() {
        let dir = tempfile::tempdir().unwrap();
        let mut guest = guest(dir.path());
        let list = r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#;
        let said = answer(&mut guest, list).unwrap();
        let names: Vec<&str> = said["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, TOOLS);
        assert_eq!(names, ["room_join", "room_wait", "room_post", "room_read"]);
    }

    #[test]
    fn the_tools_work_and_faults_come_back_as_tool_errors() {
        let dir = tempfile::tempdir().unwrap();
        let mut guest = guest(dir.path());
        let early = call(&mut guest, "room_wait", json!({ "seconds": 1 }));
        assert_eq!(early["isError"], true);
        let missing = call(&mut guest, "room_join", json!({ "room": "r" }));
        assert_eq!(missing["isError"], true);
        assert!(
            missing["content"][0]["text"]
                .as_str()
                .unwrap()
                .contains("name is missing")
        );
        let joined = call(&mut guest, "room_join", json!({ "room": "r", "name": "a" }));
        assert_eq!(joined["isError"], false);
        let bad = call(
            &mut guest,
            "room_post",
            json!({ "text": "x", "stance": "maybe" }),
        );
        assert_eq!(bad["isError"], true);
        let posted = call(
            &mut guest,
            "room_post",
            json!({ "text": "x", "stance": "open" }),
        );
        assert_eq!(posted["isError"], false, "{posted}");
        let unknown = call(&mut guest, "room_leave", json!({}));
        assert_eq!(unknown["isError"], true);
    }

    #[test]
    fn a_wait_is_bounded() {
        assert_eq!(waited(&json!({})), Duration::from_secs(45));
        assert_eq!(waited(&json!({ "seconds": 0 })), Duration::from_secs(1));
        assert_eq!(waited(&json!({ "seconds": 600 })), MOST_WAIT);
    }

    #[test]
    fn it_serves_line_by_line_until_the_input_ends() {
        let dir = tempfile::tempdir().unwrap();
        let mut guest = guest(dir.path());
        let input = "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n\n\
                     {\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n";
        let mut output = Vec::new();
        serve(&mut guest, input.as_bytes(), &mut output).unwrap();
        let lines: Vec<&str> = std::str::from_utf8(&output).unwrap().lines().collect();
        assert_eq!(lines, [r#"{"id":1,"jsonrpc":"2.0","result":{}}"#]);
    }

    #[test]
    fn a_room_is_read_from_a_number_and_only_by_a_name() {
        let dir = tempfile::tempdir().unwrap();
        let mut guest = guest(dir.path());
        call(&mut guest, "room_join", json!({ "room": "r", "name": "a" }));
        let mut read = |args: Value| {
            let answer = call(&mut guest, "room_read", args);
            let text = answer["content"][0]["text"].as_str().unwrap().to_owned();
            (text, answer["isError"].as_bool().unwrap())
        };
        let nothing = "Nothing has been said in the room r yet.".to_owned();
        assert_eq!(read(json!({ "from": 1 })), (nothing.clone(), false));
        assert_eq!(read(json!({ "from": 1, "room": "r" })), (nothing, false));
        for from in [json!({}), json!({ "from": -1 }), json!({ "from": "x" })] {
            let (text, error) = read(from);
            assert!(error && text.starts_with("from is missing"), "{text}");
        }
        for room in [json!(7), json!("other"), json!("../r"), json!("")] {
            assert!(read(json!({ "from": 1, "room": room })).1, "{room}");
        }
    }

    /// One that never ends would otherwise fill the memory.
    #[test]
    fn a_request_over_the_bound_is_refused_and_the_next_is_answered() {
        let dir = tempfile::tempdir().unwrap();
        let mut guest = guest(dir.path());
        let long = "x".repeat(33 * 1024 * 1024);
        let input = format!("{long}\n{{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}}\n");
        let mut output = Vec::new();
        serve(&mut guest, input.as_bytes(), &mut output).unwrap();
        let output = String::from_utf8(output).unwrap();
        let said: Vec<Value> = output
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect();
        assert_eq!(said.len(), 2);
        assert_eq!(said[0]["error"]["message"], "the request is too long");
        assert_eq!(said[0]["id"], Value::Null);
        assert_eq!(said[1]["id"], 1);
    }
}
