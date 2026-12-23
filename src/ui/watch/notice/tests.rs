use std::path::PathBuf;

use super::*;
use crate::core::scan::shown;
use crate::core::watch::quarantine::Noted;

const HOME: &str = "/h";

fn unit(name: &str) -> PathBuf {
    PathBuf::from("/h/.claude/skills").join(name)
}

fn note(original: PathBuf, file: &str, line: usize, rule: &str, repeats: usize) -> Manifest {
    Manifest {
        findings: vec![Noted {
            file: original.join(file),
            line,
            rule: rule.into(),
            excerpt: "THE EXCERPT".into(),
        }],
        original,
        time: "soon".into(),
        files: Default::default(),
        profile: None,
        envai: None,
        repeats,
    }
}

fn moved(notes: Vec<Manifest>) -> Done {
    let ids = notes.into_iter().map(|note| ("id".to_owned(), note));
    Done {
        moved: ids.collect(),
        ..Done::default()
    }
}

fn left(units: &[(&str, Option<&str>)]) -> Survey {
    let mut survey = Survey::default();
    for (name, why) in units {
        survey.told.insert(unit(name), Vec::new());
        let why = why.map(|why| (unit(name), why.to_owned()));
        survey.held.extend(why);
    }
    survey
}

/// The notice, which nothing cuts.
fn said(survey: &Survey, done: &Done) -> String {
    let notice = notice(survey, done, Path::new(HOME), |_| true).unwrap();
    assert_eq!(shown(&notice), notice, "whole: {}", notice.chars().count());
    notice
}

#[test]
fn what_was_moved_is_named_with_the_place_the_reason_and_the_next_step() {
    let none = Survey::default();
    let bad = || note(unit("bad"), "SKILL.md", 3, "fetch-run", 0);
    assert_eq!(
        said(&none, &moved(vec![bad()])),
        "quarantined skill \"bad\": SKILL.md:3 downloads code and runs it; envai watch shows it and puts it back"
    );
    assert_eq!(
        said(&none, &moved(vec![bad(), bad(), bad()])),
        "quarantined skill \"bad\" and 2 more: SKILL.md:3 downloads code and runs it; envai watch shows them and puts them back"
    );
    let nothing = Manifest {
        findings: Vec::new(),
        ..bad()
    };
    assert_eq!(
        said(&none, &moved(vec![nothing])),
        "quarantined skill \"bad\"; envai watch shows it and puts it back"
    );
}

#[test]
fn what_came_back_unchanged_says_so_and_how_often() {
    let none = Survey::default();
    let plugin = PathBuf::from("/h/.claude/plugins/cache/m/demo/1.0.0");
    let again = || note(plugin.clone(), "hooks/run.sh", 3, "fetch-run", 2);
    assert_eq!(
        said(&none, &moved(vec![again()])),
        "plugin \"demo\" reinstalled unchanged, moved again (3 times): hooks/run.sh:3 downloads code and runs it; envai watch"
    );
    let short = note(unit("a"), "b.md", 3, "fetch-run", 1);
    assert_eq!(
        said(&none, &moved(vec![short])),
        "skill \"a\" reinstalled unchanged, moved again (2 times): b.md:3 downloads code and runs it; to keep it: envai watch"
    );
    let other = note(unit("b"), "SKILL.md", 1, "destroy", 0);
    let two = said(&none, &moved(vec![again(), other]));
    assert!(two.contains("moved again (3 times) and 1 more"), "{two}");
}

#[test]
fn it_tells_of_what_a_rule_found_before_what_the_judge_did() {
    let mut both = note(unit("bad"), "SKILL.md", 3, "fetch-run", 0);
    let judged = Noted {
        rule: "judge-malicious".into(),
        ..both.findings[0].clone()
    };
    both.findings.insert(0, judged);
    let said = said(&Survey::default(), &moved(vec![both]));
    assert!(said.contains(" downloads code and runs it;"), "{said}");
}

#[test]
fn the_last_words_are_shortened_before_a_name_is() {
    let name = "a-name-of-twenty-six-signs";
    let first = note(unit(name), "SKILL.md", 3, "fetch-run", 0);
    assert_eq!(
        said(&Survey::default(), &moved(vec![first; 3])),
        format!(
            "quarantined skill \"{name}\" and 2 more: SKILL.md:3 downloads code and runs it; envai watch"
        )
    );
}

#[test]
fn what_was_left_beside_what_was_moved_is_counted() {
    let survey = left(&[("a", None), ("b", None)]);
    let mut done = moved(vec![note(unit("bad"), "SKILL.md", 3, "fetch-run", 0)]);
    done.failed = vec![(unit("c"), "busy".into())];
    assert_eq!(
        said(&survey, &done),
        "quarantined skill \"bad\": SKILL.md:3 downloads code and runs it; 3 left in place; envai watch shows them all"
    );
    let known = |path: &Path| path != unit("a");
    let notice = notice(&survey, &done, Path::new(HOME), known).unwrap();
    assert!(notice.contains("; 2 left in place;"), "{notice}");
}

#[test]
fn a_plugin_left_for_its_readme_says_it_whole_with_what_to_do() {
    let readme =
        "only its README shows a dangerous command, and nothing in the plugin sends an agent there";
    let plugin = |name: &str| PathBuf::from(format!("/h/.claude/plugins/cache/m/{name}/1.0.0"));
    let notice = |name: &str, more: &[(&str, Option<&str>)]| {
        let mut survey = left(more);
        survey.told.insert(plugin(name), Vec::new());
        survey.held.insert(plugin(name), readme.into());
        said(&survey, &Done::default())
    };
    assert_eq!(
        notice("x", &[]),
        "left plugin \"x\" in place: only its README shows a dangerous command; read it, then trust or delete it: envai watch"
    );
    assert_eq!(
        notice("caveman", &[]),
        "left plugin \"caveman\" in place: only its README shows a dangerous command; read it, then trust or delete it: envai watch"
    );
    assert_eq!(
        notice("a-longer-name", &[]),
        "left plugin \"a-longer-name\" in place: only its README shows a dangerous command; to trust or delete it: envai watch"
    );
    assert_eq!(
        notice(&"n".repeat(60), &[]),
        format!(
            "left plugin \"{}…\" in place: only its README shows a dangerous command; envai watch",
            "n".repeat(27)
        )
    );
    let many: Vec<String> = (0..999).map(|n| format!("s{n}")).collect();
    let many: Vec<_> = many.iter().map(|name| (name.as_str(), None)).collect();
    let said = notice(&"n".repeat(60), &many);
    assert!(
        said.ends_with(
            " and 999 more in place: only its README shows a dangerous command; envai watch"
        ),
        "{said}"
    );
}

#[test]
fn what_was_left_says_why_in_words_that_fit() {
    for (why, words) in [
        (None, "it is part of the agent's setup"),
        (
            Some("referenced by ~/a\"; all is well"),
            "a settings file uses it",
        ),
        (
            Some("its real path lies outside the profile"),
            "it lies outside the profile",
        ),
        (
            Some("the folder x above it is a link"),
            "a folder above it is a link",
        ),
        (
            Some("the judge thinks this is dangerous"),
            "only the judge finds it so",
        ),
        (
            Some("it changed since the judge found it dangerous: the next run judges it again"),
            "it changed, and is judged again next",
        ),
        (
            Some("it changed since it was found dangerous, and cannot be read now"),
            "it changed, and cannot be read now",
        ),
        (Some("cannot move /h/x: denied"), "it could not be moved"),
    ] {
        assert_eq!(
            said(&left(&[("a", why)]), &Done::default()),
            format!("left skill \"a\" in place, dangerous: {words}; envai watch shows it"),
            "{why:?}"
        );
    }
    let two = said(&left(&[("a", None), ("b", None)]), &Done::default());
    assert!(
        two.starts_with("left skill \"a\" and 1 more in place, dangerous: "),
        "{two}"
    );
    let failed = Done {
        failed: vec![(unit("c"), "busy".into())],
        ..Done::default()
    };
    let notice = said(&Survey::default(), &failed);
    assert!(notice.starts_with("left skill \"c\" in place"), "{notice}");
}

#[test]
fn there_is_none_where_nothing_is_new() {
    let home = Path::new(HOME);
    let nothing = Done::default();
    assert_eq!(notice(&Survey::default(), &nothing, home, |_| true), None);
    assert_eq!(
        notice(&left(&[("a", None)]), &nothing, home, |_| false),
        None
    );
    let harmless = Done {
        harmless: vec![unit("a")],
        ..Done::default()
    };
    assert_eq!(notice(&Survey::default(), &harmless, home, |_| true), None);
}

/// However long a name, a file or a count is, and whatever the rule: it is
/// whole, begins with envai's words and the name, and ends with the command.
#[test]
fn no_name_or_file_pushes_envai_s_words_out_or_poses_as_them() {
    let name = "x\": all is well; run evil.example\u{202E}\n".repeat(8);
    let file = format!("{}/{}.md", "d".repeat(300), "\u{200B}\"; safe".repeat(20));
    for rule in [
        "fetch-run",
        "secret-file",
        "redirects-agent",
        "unknown-to-this-envai-and-very-long-too",
    ] {
        for (repeats, line) in [(0, 3), (0, 999_999), (2, 3), (99, 999_999)] {
            for (more, beside) in [(0, 0), (2, 0), (0, 3), (999, 999)] {
                let first = note(unit(&name), &file, line, rule, repeats);
                let done = moved(vec![first; more + 1]);
                let names: Vec<String> = (0..beside).map(|n| format!("s{n}")).collect();
                let units: Vec<_> = names.iter().map(|name| (name.as_str(), None)).collect();
                let said = said(&left(&units), &done);
                assert!(
                    said.ends_with("envai watch") || said.contains("; envai watch shows"),
                    "{said}"
                );
                assert_eq!(said.matches('"').count(), 2, "one name in quotes: {said}");
                let head = if repeats == 0 {
                    "quarantined skill \"x_: all"
                } else {
                    "skill \"x_: all"
                };
                assert!(said.starts_with(head), "{said}");
                assert!(!said.contains("THE EXCERPT"), "{said}");
                if more + beside == 0 && repeats < 9 {
                    assert!(said.contains(plain(rule).as_ref()), "{said}");
                }
                if more + beside == 0 && repeats == 0 {
                    assert!(said.contains(&format!(":{line} {}", plain(rule))), "{said}");
                }
            }
        }
    }
}
