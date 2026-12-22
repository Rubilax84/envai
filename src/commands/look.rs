//! One question asked again and again beside the screen: never while its
//! last answer is still to come, and with a way to drop an answer to a
//! question an action has made old.

use std::time::{Duration, Instant};

use crate::core::aside::Aside;

pub struct Look<Job, Answer> {
    aside: Aside<Job, Answer>,
    asked: Option<Instant>,
    /// The answer to come was asked for before the last action.
    outdated: bool,
}

impl<Job: Send + 'static, Answer: Send + 'static> Look<Job, Answer> {
    pub fn start(work: impl Fn(Job) -> Answer + Send + 'static) -> Self {
        Self {
            aside: Aside::start(work),
            asked: None,
            outdated: false,
        }
    }

    pub fn is_idle(&self) -> bool {
        self.aside.is_idle()
    }

    /// Whether the last answer came and was asked for `every` ago or more.
    pub fn is_due(&self, every: Duration) -> bool {
        self.is_idle() && self.asked.is_none_or(|at| at.elapsed() >= every)
    }

    pub fn ask(&mut self, job: Job) {
        self.aside.give(job);
        self.asked = Some(Instant::now());
    }

    /// Something was changed: what is known is old, and so is an answer
    /// still to come.
    pub fn forget(&mut self) {
        self.outdated = !self.is_idle();
        self.asked = None;
    }

    /// The answer, waited for until `until` where one is to come; none
    /// where it did not come by then or is outdated.
    pub fn done(&mut self, until: Instant) -> Option<Answer> {
        let answer = self.aside.done_by(until).pop()?;
        (!std::mem::take(&mut self.outdated)).then_some(answer)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Sender, channel};

    use super::*;

    const AGES: Duration = Duration::from_secs(3600);

    /// A look whose work waits for a go on the returned sender.
    fn held() -> (Look<u8, u8>, Sender<()>) {
        let (go, gone) = channel::<()>();
        let look = Look::start(move |job| {
            let _ = gone.recv();
            job
        });
        (look, go)
    }

    fn soon() -> Instant {
        Instant::now() + Duration::from_secs(10)
    }

    #[test]
    fn it_is_due_at_first_and_then_once_answered_and_old() {
        let (mut look, go) = held();
        assert!(look.is_due(AGES), "never asked");
        look.ask(1);
        assert!(!look.is_due(Duration::ZERO), "its answer is to come");
        assert_eq!(look.done(Instant::now()), None, "nor is it waited for");
        go.send(()).unwrap();
        assert_eq!(look.done(soon()), Some(1));
        assert!(!look.is_due(AGES), "answered just now");
        assert!(look.is_due(Duration::ZERO));
    }

    #[test]
    fn an_answer_asked_for_before_an_action_is_dropped_and_asked_for_again() {
        let (mut look, go) = held();
        look.ask(1);
        look.forget();
        assert!(!look.is_due(AGES), "one question at a time still");
        go.send(()).unwrap();
        assert_eq!(look.done(soon()), None, "it is old");
        assert!(look.is_due(AGES), "due at once");
        look.ask(2);
        go.send(()).unwrap();
        assert_eq!(look.done(soon()), Some(2), "only the old one is dropped");
    }

    #[test]
    fn with_nothing_to_come_an_action_only_makes_it_due() {
        let (mut look, go) = held();
        look.ask(1);
        go.send(()).unwrap();
        assert_eq!(look.done(soon()), Some(1));
        look.forget();
        assert!(look.is_due(AGES));
        look.ask(2);
        go.send(()).unwrap();
        assert_eq!(look.done(soon()), Some(2));
    }
}
