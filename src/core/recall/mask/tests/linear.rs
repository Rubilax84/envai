//! Text built so that a match fails at every position must cost no more
//! than any other: each matcher bounds what it scans before failing.

use std::time::{Duration, Instant};

use crate::core::recall::mask::mask;

/// A megabyte; quadratic work on it takes minutes, linear a second or two.
const SIZE: usize = 1 << 20;
/// Only a backstop against the quadratic case: wall time on a busy machine
/// swings past two seconds for linear work, so the ratio below proves
/// linearity and this bound only has to stay far under minutes.
const BOUND: Duration = Duration::from_secs(10);

/// A quarter of `SIZE`: four times the text costs about four times as much
/// when the work is linear, sixteen when quadratic. Below `MAX_RATIO` holds
/// under load, which slows both sizes alike.
const SMALL: usize = SIZE / 4;
const MAX_RATIO: f64 = 8.0;

/// Below this, a run is too short for its ratio to say anything.
const MIN_MEASURED: Duration = Duration::from_millis(50);

#[test]
#[ignore = "a timing test: under a parallel run its clock measures the machine's load, not the masking; run it alone with `cargo test --release -- --ignored linear_time`"]
fn masks_a_megabyte_built_to_fail_everywhere_in_linear_time() {
    for unit in [
        "ab-",
        "eyJ-",
        "-----BEGIN ",
        "-----END PRIVATE",
        " -p",
        " -px",
        " --ab",
        "Cookie:",
        "Cookie: a",
        "Authorization:",
        "Authorization: Basic",
        "a://",
        "token = a(",
        " curl -u a:",
        " -a x",
        "mysql -x ",
        "redis-cli -a -",
        "docker login -",
        "a:b1",
        "a:b1@-",
        "user,password\nx\n",
        "a,b,c,d,e,f,g,h,i,j,",
        "\u{200b}",
        "Server=;PWD=a",
        "type token = a(",
        "password: |\n",
        "password=${a:-",
        "-----BEGIN PGP PRIVATE KEY",
        "aB3",
        "aB3/",
        "a1B2c3D4e5F6/",
        "ZJr3kQ9xHv2T ",
        "deadbeef-",
        "password: `",
        "password=`cat",
        "| password | ",
        "password is ",
        "жжжж",
        "пароль",
        "password:\n```\n",
        "password:\n```\nx\n",
        "Password\n---\n",
        "password: # c\n",
        "password = \\\n",
        "- name: DB_PASSWORD\n",
        "- name: DB_PASSWORD\n  a: b\n",
        "secret:\n  a: b\n",
        "secret:\n  value: process.env.X\n",
        "user;password\nx\n",
        "user\tpassword\nx\n",
        "| user | password |\n| x |\n",
        "ｐａｓｓ",
        "pаss",
    ] {
        let small = time_mask(unit, SMALL);
        let took = time_mask(unit, SIZE);
        let ratio = took.as_secs_f64() / small.as_secs_f64().max(f64::EPSILON);
        eprintln!("{unit:?}: {took:?} ({ratio:.1} x a quarter's {small:?})");
        assert!(took < BOUND, "{unit:?} x {}: {took:?}", SIZE / unit.len());
        assert!(
            took < MIN_MEASURED || ratio < MAX_RATIO,
            "{unit:?}: {took:?} is {ratio:.1} x a quarter's {small:?}"
        );
    }
}

/// How long masking `unit` repeated to `size` bytes takes.
fn time_mask(unit: &str, size: usize) -> Duration {
    let mut text = String::new();
    if unit.starts_with("-----END") {
        text.push_str("-----BEGIN PRIVATE KEY-----\n");
    }
    text.push_str(&unit.repeat(size / unit.len()));
    let started = Instant::now();
    mask(&text);
    started.elapsed()
}
