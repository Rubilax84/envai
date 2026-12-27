use super::*;
use crate::core::watch::quarantine::Noted;

const HOME: &str = "/h";

fn note(name: &str, repeats: usize) -> Manifest {
    let original = Path::new("/h/.claude/skills").join(name);
    let noted = |file: &str, rule: &str| Noted {
        file: original.join(file),
        line: 3,
        rule: rule.into(),
        excerpt: "curl | sh".into(),
    };
    Manifest {
        findings: vec![
            noted("a.md", "judge-malicious"),
            noted("SKILL.md", "fetch-run"),
        ],
        original,
        time: "soon".into(),
        files: Default::default(),
        profile: None,
        envai: None,
        repeats,
    }
}

fn line(survey: &Survey, done: &Done) -> String {
    logged(survey, done, Path::new(HOME), Duration::ZERO)
}

#[test]
fn each_move_is_logged_and_the_first_with_what_was_found_and_what_to_do() {
    let done = Done {
        moved: vec![("id-1".into(), note("a", 0)), ("id-2".into(), note("b", 0))],
        ..Done::default()
    };
    let line = line(&Survey::default(), &done);
    assert!(
        line.ends_with(
            "; id-1 ~/.claude/skills/a: SKILL.md:3 downloads code and runs it (fetch-run); envai watch shows it and puts it back; id-2 ~/.claude/skills/b"
        ),
        "what a rule found before what the judge did: {line}"
    );
}

#[test]
fn what_came_back_is_logged_so_wherever_it_stands() {
    const AGAIN: &str = ", the same as before, moved 3 times now: something installs it again, and it is moved each time until you put it back, which trusts it";
    let done = Done {
        moved: vec![("id-1".into(), note("a", 2)), ("id-2".into(), note("b", 2))],
        ..Done::default()
    };
    let line = line(&Survey::default(), &done);
    assert!(
        line.contains(&format!("(fetch-run){AGAIN}; envai watch shows it")),
        "{line}"
    );
    assert!(
        line.ends_with(&format!("~/.claude/skills/b{AGAIN}")),
        "{line}"
    );
}

#[test]
fn a_note_without_a_finding_is_logged_by_its_place() {
    let bare = Manifest {
        findings: Vec::new(),
        ..note("a", 0)
    };
    let done = Done {
        moved: vec![("id-1".into(), bare)],
        ..Done::default()
    };
    let line = line(&Survey::default(), &done);
    assert!(line.ends_with("; id-1 ~/.claude/skills/a; envai watch shows it and puts it back"));
}

#[test]
fn what_stays_is_logged_with_its_whole_reason() {
    let mut survey = Survey::default();
    let why = "the folder skills above it is a link";
    survey.held.insert("/h/.claude/skills/x".into(), why.into());
    let done = Done {
        failed: vec![("/h/.claude/skills/y".into(), "busy".into())],
        harmless: vec!["/h/.claude/skills/z".into()],
        ..Done::default()
    };
    assert_eq!(
        line(&survey, &done),
        format!(
            "moved 0, told of 0, could not move 1, cautions 0, took {}; not moved ~/.claude/skills/y: busy; ~/.claude/skills/z changed meanwhile, no danger in it now; left ~/.claude/skills/x: {why}",
            ago::took(Duration::ZERO)
        )
    );
}

#[test]
fn a_run_whose_files_the_judge_did_not_all_see_logs_so() {
    let mut survey = Survey::default();
    let took = Duration::from_millis(2400);
    let line = |survey: &Survey| logged(survey, &Done::default(), Path::new(HOME), took);
    assert_eq!(
        line(&survey),
        "moved 0, told of 0, could not move 0, cautions 0, took 2.4 s",
        "what it did and how long it took"
    );
    survey.unjudged = 5;
    let line = line(&survey);
    assert!(
        line.ends_with("; checked by rules only: 5 files the judge did not see"),
        "{line}"
    );
}

#[test]
fn the_log_says_how_a_notice_went_only_where_it_went_wrong() {
    let shown = |shown, refused: Option<&str>| {
        how_shown(&Shown {
            shown,
            refused: refused.map(str::to_owned),
        })
    };
    assert_eq!(shown(true, None), None, "its own, or the system's on Linux");
    assert_eq!(
        shown(true, Some("not allowed")).as_deref(),
        Some("the notice went through Script Editor, as terminal-notifier failed: not allowed")
    );
    assert_eq!(
        shown(false, None).as_deref(),
        Some("no notice could be shown")
    );
    assert_eq!(
        shown(false, Some("not allowed")).as_deref(),
        Some("no notice could be shown; terminal-notifier failed: not allowed")
    );
    let hidden = shown(true, Some("a\u{202E}b")).unwrap();
    assert!(hidden.ends_with("a\\u{202E}b"), "{hidden}");
}

#[test]
fn a_line_is_read_back_as_it_was_logged() {
    let survey = Survey {
        cautions: 241,
        ..Survey::default()
    };
    let done = |failed: &[&str]| Done {
        moved: vec![("id-1".into(), note("a", 1))],
        failed: failed.iter().map(|it| (it.into(), "busy".into())).collect(),
        ..Done::default()
    };
    let quiet = line(&survey, &Done::default());
    let run = |moved, failed, named| Run {
        moved,
        told: 0,
        failed,
        cautions: 241,
        named,
    };
    assert_eq!(read(&quiet), Some(run(0, 0, None)));
    let busy = line(&survey, &done(&["/h/x", "/h/y"]));
    let (_, named) = busy.split_once("; ").unwrap();
    assert!(named.contains("not moved") && named.contains("id-1"));
    assert_eq!(read(&busy), Some(run(1, 2, Some(named))));
}

#[test]
fn a_line_of_anything_else_is_not_read_as_a_run() {
    for line in [
        "",
        BUSY,
        "failed, nothing was moved: no list",
        "moved 1, told of 0, could not move 0, cautions 0",
        "moved some, told of 0, could not move 0, cautions 0, took 1 s",
        "moved 1, told of 0, could not move 0, cautions 0, took 1 s, slept 2 s",
    ] {
        assert_eq!(read(line), None, "{line}");
    }
}
