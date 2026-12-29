//! When a login stops working: what Claude says of it, and how it is said.

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use envai::core::account::{self, Account};
use envai::core::aside::Aside;
use envai::core::nest::Nest;
use envai::core::registry::Record;
use envai::ui::ending::{Ending, RENEW, SOON};
use envai::ui::report;

const DAY: Duration = Duration::from_secs(24 * 60 * 60);
const ENDS: &str = "2026-12-06T15:15:48.227Z";

fn ends() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(1_796_570_148_227)
}

fn said(json: &str) -> Account {
    account::parse(json.as_bytes()).unwrap()
}

#[test]
fn claude_says_when_a_login_that_is_there_ends() {
    let account = said(&format!(r#"{{"loggedIn":true,"loginExpiresAt":"{ENDS}"}}"#));
    assert_eq!(account.login_ends(), Some(ends()));
    let out = said(&format!(
        r#"{{"loggedIn":false,"loginExpiresAt":"{ENDS}"}}"#
    ));
    assert_eq!(out.login_ends(), None, "nobody is signed in to end");
    let unknown = said(&format!(r#"{{"loginExpiresAt":"{ENDS}"}}"#));
    assert_eq!(unknown.login_ends(), None, "a login nobody told of");
}

#[test]
fn what_is_not_a_moment_does_not_spoil_the_rest_of_the_answer() {
    for odd in ["null", "1796570148227", "true", "{}", r#""soon""#] {
        let account = said(&format!(
            r#"{{"loggedIn":true,"email":"a@b.c","loginExpiresAt":{odd}}}"#
        ));
        assert_eq!(account.label(), "a@b.c", "{odd}");
        assert_eq!(account.login_ends(), None, "{odd}");
    }
    let older = said(r#"{"loggedIn":true,"email":"a@b.c"}"#);
    assert_eq!(older.login_expires_at, None);
}

#[test]
fn what_claude_says_of_the_end_is_kept_in_the_status_it_gives() {
    let sly = said(&format!(
        r#"{{"loggedIn":true,"loginExpiresAt":"{ENDS}\u001b[2J"}}"#
    ));
    let kept = sly.login_expires_at.unwrap();
    assert!(
        kept.starts_with(ENDS) && !kept.contains('\u{1b}'),
        "nothing for the terminal"
    );
    let account = said(&format!(r#"{{"loggedIn":true,"loginExpiresAt":"{ENDS}"}}"#));
    let json = serde_json::to_value(&account).unwrap();
    assert_eq!(json["loginExpiresAt"], ENDS);
}

#[test]
fn a_login_ends_later_soon_or_is_over() {
    let now = ends() - SOON - Duration::from_secs(1);
    assert!(matches!(Ending::of(ends(), now), Ending::Later(_)));
    assert!(!Ending::of(ends(), now).is_pressing());
    let soon = Ending::of(ends(), ends() - SOON);
    assert_eq!(soon, Ending::Soon("7\u{a0}d".into()));
    assert!(soon.is_pressing());
    assert_eq!(soon.text(), "ends in 7\u{a0}d");
    let three = Ending::of(ends(), ends() - 3 * DAY + Duration::from_secs(4 * 3600));
    assert_eq!(three.text(), "ends in 2\u{a0}d 20\u{a0}h");
    assert_eq!(Ending::of(ends(), ends()).text(), "ends in under a minute");
    let over = Ending::of(ends(), ends() + Duration::from_millis(1));
    assert_eq!(over, Ending::Over);
    assert_eq!(over.text(), "ended");
    assert!(over.is_pressing());
}

fn status(account: &Account, now: SystemTime) -> String {
    console::set_colors_enabled(false);
    let nest = Nest::at(Path::new("/Users/x/work/shop"));
    let home = Path::new("/Users/x");
    report::status("shop", &nest, &Record::default(), account, None, home, now)
}

#[test]
fn the_status_says_when_the_login_ends_and_how_to_renew_it() {
    let account = said(&format!(
        r#"{{"loggedIn":true,"email":"a@b.c","loginExpiresAt":"{ENDS}"}}"#
    ));
    let soon = status(&account, ends() - 3 * DAY);
    assert!(soon.contains("Login     ends in 3\u{a0}d\n"), "{soon}");
    assert!(soon.contains(RENEW), "{soon}");
    let at = |page: &str, what: &str| page.find(what).unwrap();
    assert!(at(&soon, "Account") < at(&soon, "Login ") && at(&soon, "Login ") < at(&soon, "Home"));
    let later = status(&account, ends() - 20 * DAY);
    assert!(
        later.contains("Login     ends in 20\u{a0}d\n") && !later.contains(RENEW),
        "{later}"
    );
    let over = status(&account, ends() + DAY);
    assert!(
        over.contains("Login     ended\n") && over.contains(RENEW),
        "{over}"
    );
    let unsaid = status(&said(r#"{"loggedIn":true,"email":"a@b.c"}"#), ends());
    assert!(
        !unsaid.contains("Login ") && !unsaid.contains(RENEW),
        "{unsaid}"
    );
}

fn waited<T: Send + 'static>(aside: &Aside<u32, T>, count: usize) -> Vec<T> {
    let mut done = Vec::new();
    let start = Instant::now();
    while done.len() < count && start.elapsed() < Duration::from_secs(5) {
        done.extend(aside.done());
        thread::sleep(Duration::from_millis(5));
    }
    done
}

#[test]
fn work_given_aside_is_answered_in_turn_without_waiting_for_it() {
    let aside = Aside::start(|n: u32| {
        thread::sleep(Duration::from_millis(50));
        n * 2
    });
    assert!(aside.done().is_empty(), "nothing is waited for");
    for n in 1..=3 {
        aside.give(n);
    }
    assert_eq!(waited(&aside, 3), [2, 4, 6]);
    assert!(aside.done().is_empty());
}

#[test]
fn a_worker_that_fell_takes_work_without_harm() {
    let aside = Aside::start(|n: u32| -> u32 { panic!("fell on {n}") });
    aside.give(1);
    thread::sleep(Duration::from_millis(100));
    aside.give(2);
    assert!(aside.done().is_empty());
}
