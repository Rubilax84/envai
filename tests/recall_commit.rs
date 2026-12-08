//! `envai recall --commit <sha>`: the session that made a commit, the entries
//! before it that say why, and the other mentions, within the account
//! boundary. Fixtures are synthetic.
#[allow(dead_code)]
mod codex_rollouts;
#[allow(dead_code)]
mod commit_fixture;
mod support;

use std::fs;
use std::process::{Command, Stdio};

use codex_rollouts::age;
use commit_fixture::*;
use envai::core::talks;

#[test]
fn a_hash_that_is_not_seven_to_sixty_four_hex_digits_is_refused_in_one_line() {
    let (world, app) = fixture();
    for odd in ["1a2b3c", "zzzzzzz", &"a".repeat(65), "1a2b3c4 ", ""] {
        let err = stderr_of(&run_envai(&world, &app, &["recall", "--commit", odd]));
        assert_eq!(
            err.trim(),
            "✗ a commit is 7 to 64 hexadecimal digits of its hash",
            "{odd:?}"
        );
    }
    for taken in [SHORT, &"A".repeat(40), &"a".repeat(64)] {
        stdout_of(&run_envai(&world, &app, &["recall", "--commit", taken]));
    }
}

#[test]
fn words_a_session_or_show_with_commit_are_refused() {
    let (world, app) = fixture();
    for extra in [
        vec!["cache"],
        vec!["--session", MAKER],
        vec!["--show", "c0de0001#1"],
    ] {
        let mut args = vec!["recall", "--commit", SHORT];
        args.extend(extra);
        let err = stderr_of(&run_envai(&world, &app, &args));
        assert_eq!(
            err.trim(),
            "✗ --commit stands alone: no words, no --session, no --show"
        );
    }
}

#[test]
fn the_maker_comes_first_with_three_entries_before_it_then_the_other_mentions() {
    let (world, app) = fixture();
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(
        lines[0],
        format!("commit {SHORT} made at c0de0001#6 (the entries before it, then it):")
    );
    assert!(
        lines[1].starts_with("c0de0001  #3  2026-12-05 09:03  assistant  plan: rotate"),
        "{out}"
    );
    assert!(lines[2].starts_with("c0de0001  #4  2026-12-05 09:04  user  go on"));
    assert!(lines[3].starts_with("c0de0001  #5  2026-12-05 09:05  assistant  committing"));
    assert!(
        lines[4].starts_with("c0de0001  #6  2026-12-05 09:06  Bash  ")
            && lines[4].contains("[main 1a2b3c4]")
            && !lines[4].contains("hook ok"),
        "{out}"
    );
    assert_eq!(lines[5], "other mentions, newest first:");
    assert!(
        lines[6].starts_with("c0de0002  #1  2026-12-05 09:30  assistant  that commit 1a2b3c4"),
        "{out}"
    );
    assert_eq!(
        lines[7],
        "envai recall --show <address>#<n> prints an entry whole."
    );
    assert_eq!(lines.len(), 8, "{out}");
    assert!(
        !out.contains("c0de0003") && !out.contains("work account"),
        "look-alikes and another account stay out: {out}"
    );
    for address in ["c0de0001#6", "c0de0002#1"] {
        let shown = stdout_of(&run_envai(&world, &app, &["recall", "--show", address]));
        assert!(shown.starts_with(&address[..8]), "{shown}");
    }
    let shown = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--show", "c0de0001#6"],
    ));
    assert!(shown.contains("\n=> [main 1a2b3c4]"), "{shown}");
    assert!(
        !shown.contains("hook ok"),
        "a tool's output is never shown: {shown}"
    );
}

#[test]
fn the_entry_before_the_maker_is_shown_masked_and_only_three_of_them() {
    let (world, app) = fixture();
    let slug = talks::slug(&app);
    let mut early = vec![said("user", 1, &format!("keep this {SECRET} out"))];
    early.extend(ran(2, "t1", "git commit -m x", "[main 1a2b3c4] x"));
    let path = world
        .home
        .join(format!(".claude/projects/{slug}/{MAKER}.jsonl"));
    fs::write(&path, early.join("\n") + "\n").unwrap();
    age(&path, 30);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(out.contains("c0de0001  #1  2026-12-05 09:01  user  keep this [masked] out"));
    assert!(out.contains("made at c0de0001#2"), "{out}");
    assert!(!out.contains(SECRET), "{out}");

    let (world, app) = fixture();
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(
        !out.contains("#1  2026-12-05 09:01  user  step one"),
        "{out}"
    );
    assert!(!out.contains("#2  "), "only three come before it: {out}");
}

#[test]
fn a_secret_in_a_listed_entry_is_masked() {
    let (world, app) = fixture();
    let slug = talks::slug(&app);
    let path = world
        .home
        .join(format!(".claude/projects/{slug}/{LATER}.jsonl"));
    fs::write(
        &path,
        said(
            "assistant",
            30,
            &format!("1a2b3c4 key {SECRET} DB_PASSWORD=hunter2pass"),
        ) + "\n",
    )
    .unwrap();
    age(&path, 30);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(out.contains("1a2b3c4 key [masked]"), "{out}");
    assert!(
        !out.contains(SECRET) && !out.contains("hunter2pass"),
        "{out}"
    );
}

#[test]
fn a_commit_line_in_a_message_is_a_mention_not_the_maker() {
    let (world, app) = fixture();
    let slug = talks::slug(&app);
    let path = world
        .home
        .join(format!(".claude/projects/{slug}/{MAKER}.jsonl"));
    fs::write(
        &path,
        said("assistant", 6, "it printed [main 1a2b3c4] Fix the thing") + "\n",
    )
    .unwrap();
    age(&path, 30);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(
        out.starts_with(&format!(
            "commit {SHORT} first seen at c0de0001#1 (the entries before it, then it):\n"
        )),
        "the oldest mention, not a maker: {out}"
    );
    assert!(!out.contains(" made at "), "{out}");
    assert!(
        out.contains("other mentions, newest first:\nc0de0002  #1"),
        "{out}"
    );
}

#[test]
fn a_first_seen_mention_carries_the_three_entries_before_it() {
    let (world, app) = fixture();
    let slug = talks::slug(&app);
    let mut lines: Vec<String> = (1..=4)
        .map(|n| said("user", n, &format!("lead {n}")))
        .collect();
    lines.extend(ran(5, "t1", "git commit -q -m x", ""));
    lines.push(said("assistant", 6, "committed 1a2b3c4 quietly"));
    let path = world
        .home
        .join(format!(".claude/projects/{slug}/{MAKER}.jsonl"));
    fs::write(&path, lines.join("\n") + "\n").unwrap();
    age(&path, 30);
    let out = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    let seen: Vec<&str> = out.lines().take(5).collect();
    assert!(
        seen[0].starts_with(&format!("commit {SHORT} first seen at c0de0001#6")),
        "{out}"
    );
    assert!(
        seen[1].contains("#3 ") && seen[2].contains("#4 ") && seen[3].contains("#5 "),
        "{out}"
    );
    assert!(
        seen[4].contains("#6 ") && seen[4].contains("committed 1a2b3c4 quietly"),
        "{out}"
    );
}

#[test]
fn the_limit_caps_the_other_mentions_newest_first() {
    let (world, app) = fixture();
    let slug = talks::slug(&app);
    for (n, id) in ["c0de0005", "c0de0006"].iter().enumerate() {
        let id = format!("{id}-0000-4000-8000-00000000eeee");
        write(
            &world,
            ".claude",
            &slug,
            &id,
            &[said("user", 40 + n as u32, "again 1a2b3c4 here")],
        );
    }
    let out = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--commit", SHORT, "--limit", "2"],
    ));
    let mentions: Vec<&str> = out
        .lines()
        .skip_while(|l| !l.starts_with("other mentions"))
        .skip(1)
        .filter(|l| l.starts_with("c0de"))
        .collect();
    assert_eq!(mentions.len(), 2, "{out}");
    assert!(
        mentions[0].starts_with("c0de0006") && mentions[1].starts_with("c0de0005"),
        "{out}"
    );
}

#[test]
fn a_session_of_another_account_is_found_only_by_its_own_account() {
    let (world, app) = fixture();
    let work = world.home.join(".claude-work");
    let out = Command::new(env!("CARGO_BIN_EXE_envai"))
        .args(["recall", "--commit", SHORT])
        .current_dir(&app)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .envs([
            ("SHELL", "/bin/zsh"),
            ("HOME", world.home.to_str().unwrap()),
            ("CLAUDE_CONFIG_DIR", work.to_str().unwrap()),
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let out = stdout_of(&out);
    assert!(out.contains("work account names 1a2b3c4"), "{out}");
    assert!(
        !out.contains("c0de0001") && !out.contains("c0de0002"),
        "{out}"
    );
}

#[test]
fn another_folder_is_read_only_with_everywhere() {
    let (world, app) = fixture();
    write(
        &world,
        ".claude",
        "-elsewhere",
        "c0de0007-0000-4000-8000-00000000ffff",
        &[said("user", 1, "elsewhere 1a2b3c4")],
    );
    let here = stdout_of(&run_envai(&world, &app, &["recall", "--commit", SHORT]));
    assert!(!here.contains("c0de0007"), "{here}");
    let all = stdout_of(&run_envai(
        &world,
        &app,
        &["recall", "--commit", SHORT, "--everywhere"],
    ));
    assert!(all.contains("c0de0007"), "{all}");
}
