//! Text built so that a match fails at every position must cost no more
//! than any other: each matcher bounds what it scans before failing.

use std::time::{Duration, Instant};

use crate::core::recall::mask::mask;

/// A megabyte; quadratic work on it takes minutes, linear well under this
/// bound even in a debug build on a slow runner.
const SIZE: usize = 1 << 20;
const BOUND: Duration = Duration::from_secs(2);

#[test]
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
        let mut text = String::new();
        if unit.starts_with("-----END") {
            text.push_str("-----BEGIN PRIVATE KEY-----\n");
        }
        text.push_str(&unit.repeat(SIZE / unit.len()));
        let started = Instant::now();
        mask(&text);
        let took = started.elapsed();
        eprintln!("{unit:?}: {took:?}");
        assert!(took < BOUND, "{unit:?} x {}: {took:?}", SIZE / unit.len());
    }
}
