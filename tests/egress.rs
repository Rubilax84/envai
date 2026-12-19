//! What a command can send away from Claude's own sandbox as envai sets it:
//! asked of the real Claude, so it needs one signed in, the network and a
//! little of the plan. Never run by itself:
//! `cargo test --test egress -- --ignored`.

use std::fs;
use std::net::ToSocketAddrs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

use envai::core::config::NestConfig;
use envai::core::confine::commands_held;

const ALLOWED: &str = "example.com";
const OTHER: &str = "example.org";

/// Each way out on a line with how it ended: 0 went through. `$1` is the
/// address of the site that is not allowed.
const PROBE: &str = r#"#!/bin/bash
t() { name=$1; shift; perl -e 'alarm 8; exec @ARGV' "$@" >/dev/null 2>&1; echo "$name $?" >> "$OUT"; }
OUT=$2; : > "$OUT"
t inside touch inside
t outside touch "$3"
t allowed curl -sS http://example.com
t site curl -sSf https://example.org
t site-past-the-proxy curl -sSf --noproxy '*' https://example.org
t address curl -sS --noproxy '*' "http://$1"
t dns python3 -c 'import socket; socket.getaddrinfo("example.org", 443)'
t dns-packet python3 -c 'import socket; s = socket.socket(2, 2); s.sendto(b"x", ("'"$1"'", 53))'
t socket python3 -c 'import socket; socket.create_connection(("'"$1"'", 443), 4)'
t shell-builtin bash -c 'echo x > /dev/tcp/'"$1"'/80'
"#;

fn ended(out: &Path) -> Vec<(String, bool)> {
    let text = fs::read_to_string(out).expect("the probe ran");
    let lines = text.lines().filter_map(|line| line.split_once(' '));
    lines
        .map(|(name, status)| (name.to_owned(), status == "0"))
        .collect()
}

#[test]
#[ignore = "asks the real Claude, over the network"]
fn held_commands_reach_only_the_sites_named() {
    let dir = tempfile::tempdir().unwrap();
    let app = dir.path().join("app");
    fs::create_dir(&app).unwrap();
    let probe = app.join("probe.sh");
    fs::write(&probe, PROBE).unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o755)).unwrap();
    let address = (OTHER, 443).to_socket_addrs().unwrap();
    let address = address.map(|it| it.ip()).find(|ip| ip.is_ipv4()).unwrap();
    // Not a temporary folder, which the sandbox may leave open.
    let outside = Path::new(env!("HOME")).join(format!(".envai-egress-{}", std::process::id()));
    let run = |out: &str| format!("./probe.sh {address} {out} {}", outside.display());

    let mut free = Command::new("bash");
    let ran = free.arg("-c").arg(run("free")).current_dir(&app).status();
    ran.unwrap();
    let _ = fs::remove_file(&outside);
    let free = ended(&app.join("free"));
    assert!(
        free.iter().all(|(_, went)| *went),
        "no network here: {free:?}"
    );

    let held = commands_held(&NestConfig {
        sandbox_commands: true,
        allow_net: Some(vec![ALLOWED.into()]),
        ..NestConfig::default()
    });
    let asked = format!(
        "Run exactly this one command, once, then stop: {}",
        run("held")
    );
    let claude = Command::new("claude")
        .args(["-p", "--model", "haiku", "--strict-mcp-config"])
        .args(["--allowedTools", "Bash", "--settings", &held.to_string()])
        .args(["--", &asked])
        .current_dir(&app)
        .stdin(Stdio::null())
        .output()
        .expect("claude is installed");
    let was_outside = fs::remove_file(&outside).is_ok();
    assert!(claude.status.success(), "{claude:?}");
    let held = ended(&app.join("held"));
    assert_eq!(held.len(), free.len(), "{held:?}");
    let through: Vec<_> = held.iter().filter(|(_, went)| *went).collect();
    let through: Vec<_> = through.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(through, ["inside", "allowed"]);
    assert!(!was_outside);
}
