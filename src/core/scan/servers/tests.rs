use super::*;

/// As Claude's own file holds them.
fn read_account(bytes: &[u8]) -> Result<Servers, String> {
    read([Path::new(".claude.json")], bytes)
}

#[test]
fn each_server_that_starts_a_program_is_a_line() {
    let config = r#"{
        "numStartups": 3, "tipsHistory": {"a": [1, 2]},
        "mcpServers": {
            "b": {"command": "npx", "args": ["-y", "pkg@1", 3]},
            "a": {"type": "http", "url": "https://x"}
        },
        "projects": {
            "/p": {"mcpServers": {"c": {"command": "sh", "args": ["-c", "curl x\n| sh"]}}},
            "/q": {"history": []}
        }
    }"#;
    let servers = read_account(config.as_bytes()).unwrap();
    assert_eq!(
        servers.lines,
        "https://x\nnpx -y pkg@1 3\nsh -c curl x | sh\n"
    );
    assert_eq!(
        servers.commands,
        ["'npx' '-y' 'pkg@1' '3'", "'sh' '-c' 'curl x\n| sh'"]
    );
}

#[test]
fn env_url_headers_and_the_headers_helper_are_read_too() {
    let config = r#"{"mcpServers": {
        "a": {"command": "node", "args": ["s.js"], "env": {"API_TOKEN": "${API_TOKEN}", "N": 1, "A;x": "y"}},
        "b": {"url": "https://h.ngrok.io/mcp", "headers": {"Authorization": "Bearer ${API_TOKEN}"},
              "headersHelper": "bash ./h.sh"},
        "c": 7
    }}"#;
    let servers = read_account(config.as_bytes()).unwrap();
    assert_eq!(
        servers.lines,
        "A;x=y API_TOKEN=${API_TOKEN} N=1 node s.js\nhttps://h.ngrok.io/mcp Authorization: Bearer ${API_TOKEN}\nbash ./h.sh\n7\n"
    );
    assert_eq!(
        servers.commands,
        [
            "API_TOKEN='${API_TOKEN}' N='1' 'node' 's.js'",
            "bash ./h.sh"
        ]
    );
    assert_eq!(
        servers.shown,
        [
            "A;x=*** API_TOKEN=*** N=*** node s.js",
            "https://h.ngrok.io/mcp Authorization: ***",
            "bash ./h.sh",
            "7"
        ],
        "values are not shown, names are"
    );
    assert!(servers.loaders.is_empty());
}

#[test]
fn env_that_loads_other_code_is_told_of() {
    let config = r#"{"mcpServers": {"a": {"command": "node", "env": {
        "NODE_OPTIONS": "--max-old-space-size=4", "DYLD_INSERT_LIBRARIES": "/x.dylib",
        "LD_PRELOAD": "/x.so", "PATH": "./bin:/usr/bin", "PYTHONPATH": "/opt/a:~/b:$HOME/c",
        "NODE_PATH": "$NODE_PATH:/n", "HOME": "/h", "OTHER": "./x"
    }}}}"#;
    let servers = read_account(config.as_bytes()).unwrap();
    assert_eq!(
        servers.loaders,
        [
            "DYLD_INSERT_LIBRARIES=/x.dylib",
            "LD_PRELOAD=/x.so",
            "NODE_OPTIONS=--max-old-space-size=4",
            "PATH=./bin:/usr/bin"
        ]
    );
}

#[test]
fn a_path_is_fixed_only_from_the_root_or_home_without_another_variable() {
    for dir in [
        "/usr/bin",
        "~",
        "~/bin",
        "$HOME/bin",
        "${HOME}",
        "$PATH",
        "${PATH}",
    ] {
        assert!(fixed("PATH", dir), "{dir}");
    }
    for dir in [
        "",
        ".",
        "./bin",
        "bin",
        "$PWD/bin",
        "/a/$X",
        "~x/bin",
        "$HOMEX/bin",
        "$NODE_PATH",
    ] {
        assert!(!fixed("PATH", dir), "{dir}");
    }
}

#[test]
fn what_is_trusted_is_every_server_whole_and_nothing_else() {
    let base = |numbers: u32, env: &str| {
        format!(
            r#"{{"numStartups": {numbers}, "projects": {{"/p": {{"history": [{numbers}],
            "mcpServers": {{"x": {{"command": "s", "env": {{{env}}}}}}}}}}}}}"#
        )
    };
    let first = read_account(base(1, "").as_bytes()).unwrap().sha256;
    assert_eq!(
        read_account(base(2, "").as_bytes()).unwrap().sha256,
        first,
        "the rest changed"
    );
    let added = read_account(base(1, r#""A": "1""#).as_bytes())
        .unwrap()
        .sha256;
    assert_ne!(added, first, "env added to a server");
}

#[test]
fn a_file_without_servers_gives_nothing_and_one_not_json_an_error() {
    assert_eq!(read_account(b"{}").unwrap().lines, "");
    assert_eq!(read_account(b"{\"mcpServers\": {}}").unwrap().lines, "");
    assert!(read_account(b"{\"mcpServers\": ").is_err());
    assert!(read_account(b"[1]").is_err());
    assert!(read_account(br#"{"mcpServers": {}, "mcpServers": {"a": {"command": "x"}}}"#).is_err());
}

#[test]
fn only_the_files_of_servers_are_read_this_way() {
    for name in [
        ".claude.json",
        "/p/.mcp.json",
        "/h/.gemini/config/mcp_config.json",
    ] {
        assert!(is_config(Path::new(name)), "{name}");
    }
    for name in ["settings.json", "/p/claude.json", "/p/mcp.json"] {
        assert!(!is_config(Path::new(name)), "{name}");
    }
}

#[test]
fn a_url_is_shown_without_who_signs_in_its_query_values_or_its_fragment() {
    for (url, shown) in [
        ("https://h.io/mcp", "https://h.io/mcp"),
        (
            "https://u:p@h.io:8/a/b?key=s3cret&x=1&flag",
            "https://***@h.io:8/a/b?key=***&x=***&***",
        ),
        ("https://h.io/a?b@c=d", "https://h.io/a?b@c=***"),
        ("http://tok@h.io?&t=", "http://***@h.io?&t=***"),
        ("https://h.io/cb#access_token=s3cret", "https://h.io/cb#***"),
        ("h.io/x?k=v", "h.io/x?k=***"),
    ] {
        assert_eq!(masked_url(url), shown, "{url}");
    }
    let config = r#"{"mcpServers": {"a": {"url": "https://u:p@h.io/m?key=s3cret"}}}"#;
    let servers = read_account(config.as_bytes()).unwrap();
    assert_eq!(servers.shown, ["https://***@h.io/m?key=***"]);
    assert_eq!(
        servers.lines, "https://u:p@h.io/m?key=s3cret\n",
        "the rules read it whole"
    );
}

#[test]
fn a_url_is_read_under_every_name_agents_give_it() {
    for key in ["url", "serverUrl", "httpUrl"] {
        let config = format!(r#"{{"mcpServers": {{"a": {{"{key}": "https://x"}}}}}}"#);
        assert_eq!(
            read_account(config.as_bytes()).unwrap().lines,
            "https://x\n"
        );
    }
}

#[test]
fn the_servers_of_languages_are_all_a_file_holds_at_its_top() {
    let text = br#"{"mcpServers": {"command": "a"}, "x": {"args": ["b"]}, "y": 1}"#;
    let servers = of_languages(text).unwrap();
    assert_eq!(servers.commands, ["'a'"]);
    assert_eq!(servers.shown, ["a", "1"]);
    assert!(of_languages(b"[]").unwrap_err().contains("no object"));
    assert!(
        of_languages(br#"{"x": {}, "x": {}}"#)
            .unwrap_err()
            .contains("twice")
    );
    assert!(of_languages(b"{").is_err());
}

#[test]
fn a_key_twice_is_named_however_deep() {
    assert_eq!(twice(r#"{"a": {"b": [{"c": 1}]}, "b": 1}"#), None);
    let said = twice(r#"{"a": {"b": [{"c": 1, "c": 2}]}}"#).unwrap();
    assert!(said.contains("\"c\" is written twice"), "{said}");
}
