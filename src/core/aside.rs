//! Work done away from the screen, one piece after another, each answered
//! as soon as it is done, so the screen never waits for it.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

pub struct Aside<Job, Answer> {
    jobs: Sender<Job>,
    answers: Receiver<Answer>,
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
        Self { jobs, answers }
    }

    /// A worker that stopped takes no more work, and nothing waits for it.
    pub fn give(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    /// What is done by now, the oldest first.
    pub fn done(&self) -> Vec<Answer> {
        self.answers.try_iter().collect()
    }
}
