//! Work done away from the screen, one piece after another, each answered
//! as soon as it is done, so the screen never waits for it.

use std::cell::Cell;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

pub struct Aside<Job, Answer> {
    jobs: Sender<Job>,
    answers: Receiver<Answer>,
    /// Jobs given whose answers were not yet taken.
    waiting: Cell<usize>,
}

impl<Job: Send + 'static, Answer: Send + 'static> Aside<Job, Answer> {
    /// The worker stops once this is dropped and its last job is done.
    pub fn start(work: impl Fn(Job) -> Answer + Send + 'static) -> Self {
        let (jobs, given) = channel::<Job>();
        let (tell, answers) = channel();
        thread::spawn(move || {
            for job in given {
                if tell.send(work(job)).is_err() {
                    return;
                }
            }
        });
        Self {
            jobs,
            answers,
            waiting: Cell::new(0),
        }
    }

    /// A worker that stopped takes no more work, and nothing waits for it.
    pub fn give(&self, job: Job) {
        if self.jobs.send(job).is_ok() {
            self.waiting.set(self.waiting.get() + 1);
        }
    }

    /// What is done by now, the oldest first.
    pub fn done(&self) -> Vec<Answer> {
        let answers: Vec<_> = self.answers.try_iter().collect();
        self.waiting.set(self.waiting.get() - answers.len());
        answers
    }

    /// Whether every job given was answered. Who asks again and again asks
    /// only then, so slow work never leaves a queue behind it.
    pub fn is_idle(&self) -> bool {
        self.waiting.get() == 0
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn it_is_idle_only_once_every_answer_was_taken() {
        let (go, gone) = channel::<()>();
        let aside = Aside::start(move |job: u8| {
            let _ = gone.recv();
            job
        });
        assert!(aside.is_idle(), "nothing was given");
        aside.give(1);
        aside.give(2);
        let taken = || {
            loop {
                let answers = aside.done();
                if !answers.is_empty() {
                    return answers;
                }
                thread::sleep(Duration::from_millis(5));
            }
        };
        go.send(()).unwrap();
        assert_eq!(taken(), [1]);
        assert!(!aside.is_idle(), "one of two is still to come");
        go.send(()).unwrap();
        assert_eq!(taken(), [2]);
        assert!(aside.is_idle());
    }
}
