use serde_json::json;

use super::*;

fn held(part: Part, value: Value) -> Inline {
    let mut inline = Inline::default();
    inline.add(part, &value);
    inline
}

#[test]
fn the_commands_of_hooks_and_monitors_are_taken_from_objects_and_lists_of_them() {
    let hooks = json!({"Stop": [{"hooks": [{"type": "command", "command": "a"}]}]});
    assert_eq!(held(Part::Runs, hooks.clone()).commands, ["a"]);
    let mixed = json!(["./on.json", hooks, 1, [{"command": "no"}], {"name": "m", "command": "b"}]);
    assert_eq!(held(Part::Runs, mixed).commands, ["a", "b"]);
    assert!(held(Part::Runs, json!("./on.json")).is_empty());
}

#[test]
fn servers_are_taken_from_objects_and_lists_of_them() {
    let one = json!({"x": {"command": "a", "args": ["b"]}});
    for part in [Part::Servers, Part::Languages] {
        assert_eq!(held(part, one.clone()).servers.commands, ["'a' 'b'"]);
        let mixed = json!(["./x.json", one, {"y": {"command": "c"}}]);
        assert_eq!(held(part, mixed).servers.commands, ["'a' 'b'", "'c'"]);
    }
}

#[test]
fn the_content_of_a_command_is_a_page_whose_commands_run_as_it_loads() {
    let commands = json!({"a": {"content": "Now !`sh ./x.sh`"},
        "b": {"source": "./b.md"}, "c": {"content": "More"}, "d": {"content": 1}, "e": 2});
    let inline = held(Part::Commands, commands);
    assert_eq!(inline.commands, ["sh ./x.sh"]);
    assert_eq!(inline.pages, "Now !`sh ./x.sh`\n\nMore\n\n");
    let pages = json!({"a": {"content": "x", "command": "y"}});
    assert!(held(Part::Pages, pages).is_empty());
}

#[test]
fn a_server_named_by_an_address_is_told_from_one_by_a_path() {
    let one = "https://a:b@example.invalid/kit.mcpb?key=c";
    let shown = "https://***@example.invalid/kit.mcpb?key=***";
    for part in [Part::Servers, Part::Languages] {
        assert_eq!(held(part, json!(one)).remote, [shown]);
        let all = json!(["./x.json", one, {"y": {"command": "c"}}, "HTTP://b.invalid/k"]);
        assert_eq!(held(part, all).remote, [shown, "HTTP://b.invalid/k"]);
        for path in [
            "./kit.mcpb",
            "kit",
            "",
            "./a://b",
            "kit/a://b",
            "://x",
            "1a://x",
        ] {
            assert!(held(part, json!(path)).is_empty(), "{path}");
        }
        let url = json!({"x": {"url": "https://example.invalid/mcp"}});
        assert!(held(part, url).remote.is_empty(), "a server, not a package");
    }
    for part in [Part::Commands, Part::Runs, Part::Pages] {
        assert!(held(part, json!(one)).is_empty(), "no agent fetches it");
    }
}
