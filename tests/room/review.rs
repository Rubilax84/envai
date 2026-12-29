//! `envai room reopen` and `envai room decision` as a person and as an agent
//! run them. No agent is started: what members say is posted straight into
//! the rooms, and HOME is the test world's.

use std::path::PathBuf;
use std::process::Stdio;

use crate::support::at_a_terminal;
use crate::support::cli::{Cli, said};
use envai::core::room::entry::Stance;
use envai::core::room::floor::{drop_awaited, post};
use envai::core::room::store::{Room, Rooms};
use envai::core::room::turns::state;
use serde_json::{Value, json};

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

fn at_terminal(cli: &Cli, args: &[&str]) -> (bool, String) {
    let mut script = at_a_terminal(&cli.envai(&[]), env!("CARGO_BIN_EXE_envai"), args);
    script.current_dir(cli.world.root()).stdin(Stdio::piped());
    said(&script.output().unwrap())
}

fn dir(cli: &Cli) -> PathBuf {
    cli.world.home.join(".config/envai/rooms")
}

fn room(cli: &Cli, name: &str) -> Room {
    Rooms::at(dir(cli)).room(name).unwrap()
}

fn open(cli: &Cli, name: &str) {
    ok(
        cli,
        &[
            "room", "open", name, "--topic", "Name it", "--member", "A=claude", "--member",
            "B=codex",
        ],
    );
}

fn settle(cli: &Cli, name: &str, summary: &str) {
    for (member, text) in [("A", "yes"), ("B", "yes"), ("A", summary)] {
        post(&room(cli, name), member, text, Stance::Agree).unwrap();
    }
}

fn drop_next(cli: &Cli, name: &str) {
    let room = room(cli, name);
    let now = state(&room.setup, &room.entries().unwrap());
    assert!(drop_awaited(&room, &now, "gone").unwrap());
}

fn rewrite(cli: &Cli, name: &str, change: impl FnOnce(&mut Value)) {
    let file = dir(cli).join(name).join("room.json");
    let mut setup = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    change(&mut setup);
    std::fs::write(file, setup.to_string()).unwrap();
}

const REOPEN: [&str; 7] = [
    "room",
    "reopen",
    "name",
    "--fact",
    "the name is taken",
    "--asked",
    "is it free?",
];

#[test]
fn an_agent_reopens_a_room_only_with_what_the_person_asked() {
    let cli = Cli::new();
    open(&cli, "name");
    settle(&cli, "name", "Call it nest.");
    let refused = fails(&cli, &REOPEN[..5]);
    assert!(refused.contains("--asked"), "{refused}");
    assert!(!dir(&cli).join("name.2").exists());

    let opened = ok(&cli, &REOPEN);
    assert_eq!(
        opened,
        "Opened name.2, a review of name.\nStart its agents here: envai room start name.2\n"
    );
    let setup = std::fs::read(dir(&cli).join("name.2/room.json")).unwrap();
    let setup: Value = serde_json::from_slice(&setup).unwrap();
    let review = json!({ "root": "name", "number": 2, "follows": "name",
        "fact": "the name is taken", "asked": "is it free?", "by": "program" });
    assert_eq!(setup["review"], review);
    let pending = fails(&cli, &REOPEN);
    assert!(pending.contains("envai room start name.2"), "{pending}");
}

#[test]
fn the_person_reopens_a_room_with_a_fact_alone() {
    let cli = Cli::new();
    open(&cli, "name");
    settle(&cli, "name", "Call it nest.");
    let (good, opened) = at_terminal(&cli, &REOPEN[..5]);
    assert!(good && opened.contains("Opened name.2"), "{opened}");
    settle(&cli, "name.2", "Call it egg.");
    let told = ok(&cli, &["room", "decision", "name"]);
    assert!(told.contains("\nReopened by the person.\n"), "{told}");
}

#[test]
fn the_decision_that_holds_is_all_that_is_printed() {
    let cli = Cli::new();
    open(&cli, "name");
    let none = cli.envai(&["room", "decision", "name"]).output().unwrap();
    assert_eq!(none.status.code(), Some(1));
    assert!(none.stdout.is_empty());
    let error = String::from_utf8_lossy(&none.stderr).into_owned();
    assert!(
        error.contains("nothing is decided yet: name is not finished yet"),
        "{error}"
    );

    settle(&cli, "name", "Call it nest.");
    let first = cli.envai(&["room", "decision", "name"]).output().unwrap();
    assert!(first.status.success() && first.stderr.is_empty());
    let first = String::from_utf8(first.stdout).unwrap();
    let year = |text: &str| text.starts_with("Decision of name, 20");
    assert!(
        year(&first)
            && first.ends_with(": every member agreed\n\nWhat was decided:\n> Call it nest.\n"),
        "{first}"
    );

    ok(&cli, &REOPEN);
    let pending = ok(&cli, &["room", "decision", "name.2"]);
    assert!(
        year(&pending)
            && pending.ends_with(
                "\nname.2 is not finished yet: this decision still holds.\n\nWhat was decided:\n> Call it nest.\n"
            ),
        "{pending}"
    );

    drop_next(&cli, "name.2");
    post(&room(&cli, "name.2"), "B", "Call it egg.", Stance::Agree).unwrap();
    let anew = ok(&cli, &["room", "decision", "name"]);
    assert!(anew.starts_with("Decision of name.2, 20"), "{anew}");
    assert!(
        anew.ends_with(
            ": written by one member, not agreed by the others\n\
             It stands in place of what was decided up to name.\n\
             Reopened by a program, which says the person asked:\n> is it free?\n\
             The new fact given:\n> the name is taken\n\nWhat was decided:\n> Call it egg.\n"
        ),
        "{anew}"
    );
}

#[test]
fn no_code_in_a_fact_or_a_summary_reaches_the_terminal() {
    let cli = Cli::new();
    let codes = "\x1b]52;c;aGk=\x07\x1b[2J\u{009b}\u{202e}";
    open(&cli, "name");
    settle(&cli, "name", "Call it nest.");
    ok(&cli, &REOPEN);
    settle(&cli, "name.2", &format!("egg {codes}"));
    // The writer strips some of them. Exercise the reader with all.
    rewrite(&cli, "name.2", |setup| {
        setup["review"]["fact"] = json!(format!("taken {codes}"));
        setup["review"]["asked"] = json!(format!("free {codes}"));
    });
    let told = ok(&cli, &["room", "decision", "name"]);
    assert!(
        told.contains("> taken �") && told.contains("> free �"),
        "{told}"
    );
    assert!(told.contains("\n> egg �"), "{told}");
    assert!(!told.contains(['\x1b', '\x07', '\u{009b}', '\u{202e}']));
}

#[test]
fn a_room_whose_setup_leads_elsewhere_is_refused() {
    let cli = Cli::new();
    open(&cli, "name");
    settle(&cli, "name", "Call it nest.");
    ok(&cli, &REOPEN);
    for field in ["root", "follows"] {
        rewrite(&cli, "name.2", |setup| {
            setup["review"] = json!({ "root": "name", "number": 2, "follows": "name",
                "fact": "f", "by": "person" });
            setup["review"][field] = json!("../x");
        });
        for args in [&["room", "decision", "name"][..], &REOPEN] {
            let refused = fails(&cli, args);
            assert!(refused.contains("'../x' cannot be a name"), "{refused}");
        }
    }
}

#[test]
fn a_room_kept_before_there_were_reviews_is_reopened() {
    let cli = Cli::new();
    open(&cli, "name");
    let file = dir(&cli).join("name/room.json");
    let old = r#"{"topic":"Name it","members":[{"name":"A","agent":"claude"},{"name":"B","agent":"codex"}],"rounds":2}"#;
    std::fs::write(file, old).unwrap();
    settle(&cli, "name", "Call it nest.");
    ok(&cli, &REOPEN);
    let review = room(&cli, "name.2").setup;
    assert_eq!((review.rounds, review.turn_limit), (2, 5));
}

#[test]
fn a_reviewed_room_names_its_review_wherever_it_is_shown() {
    let cli = Cli::new();
    open(&cli, "name");
    let open_yet = ok(&cli, &["room", "show", "name"]);
    settle(&cli, "name", "Call it nest.");
    let alone = ok(&cli, &["room", "show", "name"]);
    assert!(!open_yet.contains("reviewed") && !alone.contains("reviewed"));
    ok(&cli, &REOPEN);
    for follow in [
        &["room", "show", "name"][..],
        &["room", "show", "name", "-f"],
    ] {
        let shown = ok(&cli, follow);
        assert!(
            shown.ends_with(
                "; the summary is written\n— reviewed in name.2: envai room show name.2\n"
            ),
            "{shown}"
        );
    }
    let listing = ok(&cli, &["room", "list"]);
    let rows: Vec<&str> = listing.lines().collect();
    assert!(
        rows[0].starts_with("name.2  waiting on A · round 1  "),
        "{listing}"
    );
    assert!(rows[0].ends_with("  Name it"), "{listing}");
    let reviewed = "name  everyone agreed · reviewed in name.2  ";
    assert!(
        rows[1].starts_with(reviewed) && rows[1].ends_with("  Name it"),
        "{listing}"
    );

    settle(&cli, "name.2", "Call it egg.");
    std::fs::remove_dir_all(dir(&cli).join("name")).unwrap();
    let unclear = ok(&cli, &["room", "show", "name.2"]);
    assert!(
        unclear.contains("— cannot tell whether it was reviewed: the room name is missing"),
        "{unclear}"
    );
    // What is left of it would be taken for the decision of a new room.
    let args = ["room", "open", "name", "--topic", "Another"];
    let refused = fails(&cli, &args);
    assert!(
        refused.contains("still in") && refused.contains(": name.2. "),
        "{refused}"
    );
    std::fs::rename(dir(&cli).join("name.2"), cli.world.home.join("aside")).unwrap();
    ok(&cli, &args);
}

#[test]
fn a_decision_with_a_time_no_calendar_has_is_still_printed() {
    let cli = Cli::new();
    open(&cli, "name");
    settle(&cli, "name", "Call it nest.");
    let log = dir(&cli).join("name/log.jsonl");
    let kept = std::fs::read_to_string(&log).unwrap();
    for at in [i64::MAX as u64, u64::MAX] {
        let damaged = kept.lines().map(|line| {
            let mut entry: Value = serde_json::from_str(line).unwrap();
            entry["at"] = at.into();
            format!("{entry}\n")
        });
        std::fs::write(&log, damaged.collect::<String>()).unwrap();
        let told = ok(&cli, &["room", "decision", "name"]);
        assert!(told.starts_with("Decision of name, 19"), "{told}");
        assert!(told.ends_with(":\n> Call it nest.\n"), "{told}");
        ok(&cli, &["room", "show", "name"]);
        ok(&cli, &["room", "list"]);
    }
}
