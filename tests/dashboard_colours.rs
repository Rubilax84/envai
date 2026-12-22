//! The dashboard is painted in what the terminal it runs in can show: envai
//! itself, in a terminal of its own driven by `expect`, as in
//! `dashboard_actions`.
#![cfg(target_os = "macos")]

mod support;

use std::fs;
use std::process::Command;

use support::World;

/// How the colours of 24 bits and of the 256 are written to a terminal.
const TRUE: &str = "8;2;";
const INDEXED: &str = "8;5;";

/// All the dashboard writes to a terminal with this in its environment.
fn written(env: &str) -> String {
    let world = World::new();
    let log = world.home.join("screen.log");
    let script = format!(
        r#"set timeout 20
log_file -noappend {{{log}}}
set env(HOME) {{{home}}}
set env(PATH) /usr/bin:/bin
set env(TERM) xterm-256color
set env(ENVAI_NO_UPDATE_CHECK) 1
{env}
cd {{{home}/work/app}}
set stty_init "rows 40 columns 130"
spawn -noecho {envai}
expect_after -re "\033\\\[6n" {{ send "\033\[1;1R"; exp_continue }}
expect -ex "quit" {{}} timeout {{ exit 2 }}
catch {{ send -- "q" }}
catch {{ expect eof {{}} timeout {{ exit 5 }} }}
"#,
        log = log.display(),
        home = world.home.display(),
        envai = env!("CARGO_BIN_EXE_envai"),
    );
    let ran = Command::new("/usr/bin/expect")
        .arg(world.write("drive.exp", &script))
        .env_clear()
        .output()
        .unwrap();
    let written = fs::read_to_string(&log).unwrap_or_default();
    assert!(ran.status.success(), "{:?} {written}", ran.status.code());
    written
}

#[test]
fn a_terminal_that_says_it_has_24_bit_colour_is_painted_in_it() {
    let written = written("set env(COLORTERM) truecolor");
    assert!(written.contains(TRUE) && !written.contains(INDEXED));
}

#[test]
fn any_other_terminal_is_painted_in_the_256_colours() {
    let written = written("");
    assert!(written.contains(INDEXED) && !written.contains(TRUE));
}
