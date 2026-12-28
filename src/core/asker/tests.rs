use std::os::unix::fs::PermissionsExt;
use std::time::Instant;

use serde_json::json;

use super::*;

struct Here {
    dir: tempfile::TempDir,
}

impl Here {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
        }
    }

    fn config(&self) -> PathBuf {
        self.dir.path().join("config")
    }

    /// A program of these `lines` let to ask.
    fn asker(&self, lines: &str) -> Asker {
        let program = self.dir.path().join("helper");
        fs::write(&program, format!("#!/bin/sh\n{lines}\n")).unwrap();
        Offered::read(&program)
            .unwrap()
            .enroll(&self.config())
            .unwrap();
        Asker::load(&self.config()).unwrap()
    }

    fn says(&self, lines: &str) -> Result<Said> {
        self.asker(lines).ask(&json!({}), Duration::from_secs(5))
    }
}

#[test]
fn a_plain_answer_is_one_and_anything_else_is_none() {
    let here = Here::new();
    let says = |answer: &str| here.says(&format!("printf '%s' '{answer}'"));
    let allow = r#"{"version":1,"answer":"allow"}"#;
    assert_eq!(says(allow).unwrap(), Said::Allow);
    let deny = r#"{"version":1,"answer":"deny"}"#;
    assert_eq!(says(deny).unwrap(), Said::Deny);
    for other in [
        "",
        "allow",
        r#"{"answer":"allow"}"#,
        r#"{"version":2,"answer":"allow"}"#,
        r#"{"version":1,"answer":"Allow"}"#,
        r#"{"version":1,"answer":true}"#,
        r#"{"version":1,"answer":"allow","but":"not this"}"#,
        r#"{"version":1,"answer":"deny","answer":"allow"}"#,
        r#"{"version":1,"answer":"allow"}{"version":1,"answer":"allow"}"#,
        r#"{"version":1,"answer":"allow""#,
    ] {
        assert!(says(other).is_err(), "{other}");
    }
    let failed = here.says(&format!("printf '%s' '{allow}'; exit 3"));
    assert!(failed.unwrap_err().to_string().contains("ended with"));
}

#[test]
fn silence_is_no_answer_and_leaves_nothing_running() {
    let here = Here::new();
    let asker = here.asker(r#"sleep 30 & sleep 30; printf '{"version":1,"answer":"allow"}'"#);
    let started = Instant::now();
    assert!(asker.ask(&json!({}), Duration::from_millis(300)).is_err());
    assert!(!asker.takes(&json!({}), Duration::from_millis(300)));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn it_gets_the_question_whole_and_nothing_of_the_surroundings() {
    let here = Here::new();
    let got = here.dir.path().join("got");
    let asker = here.asker(&format!(
        "cat > '{0}'; pwd > '{0}-in'; env > '{0}-env'; printf '{{\"version\":1,\"answer\":\"deny\"}}'",
        got.display()
    ));
    // More than a pipe holds.
    let question = json!({ "text": "x".repeat(300_000), "odd": "\u{202e}'\"\n" });
    let said = asker.ask(&question, Duration::from_secs(5)).unwrap();
    assert_eq!(said, Said::Deny);
    let read: Value = serde_json::from_slice(&fs::read(&got).unwrap()).unwrap();
    assert_eq!(read, question);
    let beside = |end: &str| fs::read_to_string(format!("{}{end}", got.display())).unwrap();
    assert_eq!(beside("-in"), "/\n");
    let env = beside("-env");
    let own = ["PWD=", "SHLVL=", "_=", "OLDPWD=", "PATH="]; // the shell's own
    let more: Vec<_> = env
        .lines()
        .filter(|line| !own.iter().any(|name| line.starts_with(name)))
        .filter(|line| !line.starts_with("__CF_USER_TEXT_ENCODING="))
        .collect();
    assert_eq!(more, Vec::<&str>::new());
}

#[test]
fn a_notice_is_taken_only_where_it_says_so() {
    let here = Here::new();
    let takes = |said: &str| {
        let asker = here.asker(&format!("printf '%s' '{said}'"));
        asker.takes(&json!({}), Duration::from_secs(5))
    };
    assert!(takes(r#"{"version":1,"shown":true}"#));
    for not in [
        "",
        r#"{"version":1,"shown":false}"#,
        r#"{"version":2,"shown":true}"#,
        r#"{"version":1,"answer":"allow"}"#,
    ] {
        assert!(!takes(not), "{not}");
    }
}

#[test]
fn what_is_put_in_its_place_later_is_never_asked() {
    let here = Here::new();
    let allow = r#"printf '{"version":1,"answer":"allow"}'"#;
    let asker = here.asker(r#"printf '{"version":1,"answer":"deny"}'"#);
    let source = here.dir.path().join("helper");
    assert_eq!(asker.from(), source.canonicalize().unwrap());
    fs::write(&source, format!("#!/bin/sh\n{allow}\n")).unwrap();
    let ask = |asker: &Asker| asker.ask(&json!({}), Duration::from_secs(5));
    assert_eq!(
        ask(&asker).unwrap(),
        Said::Deny,
        "envai's own copy is asked"
    );
    let copy = here.config().join("asker/program");
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(
        (mode(&copy), mode(&here.config().join("asker"))),
        (0o700, 0o700)
    );
    fs::write(&copy, format!("#!/bin/sh\n{allow}\n")).unwrap();
    assert!(!asker.is_as_let());
    let error = ask(&asker).unwrap_err().to_string();
    assert!(error.contains("not as you let it"), "{error}");
    fs::remove_file(&copy).unwrap();
    std::os::unix::fs::symlink(&source, &copy).unwrap();
    assert!(ask(&asker).is_err(), "nor through a link");
}

#[test]
fn none_is_let_until_one_is_and_once_it_is_taken_back() {
    let here = Here::new();
    assert_eq!(Asker::load(&here.config()), None);
    assert!(!remove(&here.config()).unwrap());
    here.asker("exit 0");
    assert!(Asker::load(&here.config()).unwrap().is_as_let());
    assert!(remove(&here.config()).unwrap());
    assert_eq!(Asker::load(&here.config()), None);
    assert!(!here.config().join("asker").exists());
    fs::create_dir_all(here.config().join("asker")).unwrap();
    fs::write(here.config().join("asker/asker.json"), "junk").unwrap();
    assert_eq!(Asker::load(&here.config()), None);
}

#[test]
fn only_a_program_that_can_be_read_is_offered() {
    let here = Here::new();
    let path = |name: &str| here.dir.path().join(name);
    fs::write(path("empty"), "").unwrap();
    for name in ["none", "empty", "."] {
        assert!(Offered::read(&path(name)).is_err(), "{name}");
    }
}
