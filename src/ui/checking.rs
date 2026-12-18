//! The line a person sees while envai checks what an agent will read before
//! it starts: the rules take a fraction of a second, a judge asked about
//! files it has not seen can take several.

use std::io::IsTerminal;
use std::time::Duration;

use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};

/// How long a check runs before it is shown: a quick one shows nothing.
const UNSEEN: Duration = Duration::from_millis(300);
const TICK: Duration = Duration::from_millis(100);

/// A spinner on the terminal's error stream, shown once the check has run
/// for `UNSEEN`, and taken off the screen, line and all, when it stops.
/// Where stderr is no terminal it is never shown, so what a script reads
/// stays as it was. A bar that stopped is never drawn again, so one shown
/// after it stopped shows nothing.
pub struct Checking {
    bar: ProgressBar,
}

impl Checking {
    /// Before `title` starts.
    pub fn start(title: &str) -> Self {
        let terminal = std::io::stderr().is_terminal();
        Self::on(title, terminal.then(ProgressDrawTarget::stderr))
    }

    /// Shown on `target` where there is one.
    fn on(title: &str, target: Option<ProgressDrawTarget>) -> Self {
        let bar = ProgressBar::with_draw_target(None, ProgressDrawTarget::hidden());
        let style = ProgressStyle::with_template("{spinner} envai: {msg} {elapsed}");
        bar.set_style(style.expect("the template is valid"));
        bar.set_message(format!("checking what {title} will read"));
        if let Some(target) = target {
            let bar = bar.clone();
            std::thread::spawn(move || {
                std::thread::sleep(UNSEEN);
                bar.set_draw_target(target);
                bar.enable_steady_tick(TICK);
            });
        }
        Self { bar }
    }

    /// The judge `id` is asked about the files it has not seen.
    pub fn judging(&self, id: &str) {
        self.bar
            .set_message(format!("asking {id} about files it has not seen"));
    }

    /// Off the screen, before anything else is printed.
    pub fn stop(&self) {
        self.bar.finish_and_clear();
    }
}

impl Drop for Checking {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use indicatif::TermLike;

    use super::*;

    /// A terminal that keeps what is written to it.
    #[derive(Debug, Clone, Default)]
    struct Kept(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

    impl Kept {
        fn said(&self) -> Vec<String> {
            self.0.lock().unwrap().clone()
        }

        fn put(&self, what: String) -> io::Result<()> {
            self.0.lock().unwrap().push(what);
            Ok(())
        }
    }

    impl TermLike for Kept {
        fn width(&self) -> u16 {
            80
        }
        fn move_cursor_up(&self, n: usize) -> io::Result<()> {
            self.put(format!("up {n}"))
        }
        fn move_cursor_down(&self, n: usize) -> io::Result<()> {
            self.put(format!("down {n}"))
        }
        fn move_cursor_right(&self, _: usize) -> io::Result<()> {
            Ok(())
        }
        fn move_cursor_left(&self, _: usize) -> io::Result<()> {
            Ok(())
        }
        fn write_line(&self, s: &str) -> io::Result<()> {
            self.put(s.to_owned())
        }
        fn write_str(&self, s: &str) -> io::Result<()> {
            self.put(s.to_owned())
        }
        fn clear_line(&self) -> io::Result<()> {
            self.put("clear".to_owned())
        }
        fn flush(&self) -> io::Result<()> {
            Ok(())
        }
    }

    fn on(kept: &Kept) -> Checking {
        let target = ProgressDrawTarget::term_like(Box::new(kept.clone()));
        Checking::on("Claude", Some(target))
    }

    fn mentions(said: &[String], text: &str) -> bool {
        said.iter().any(|it| it.contains(text))
    }

    #[test]
    fn a_quick_check_shows_nothing() {
        let kept = Kept::default();
        let checking = on(&kept);
        std::thread::sleep(UNSEEN / 2);
        assert!(kept.said().is_empty(), "not yet: {:?}", kept.said());
        checking.stop();
        std::thread::sleep(UNSEEN * 2);
        assert!(kept.said().is_empty(), "nor after: {:?}", kept.said());
    }

    #[test]
    fn a_long_check_says_what_it_does_and_leaves_no_line() {
        let kept = Kept::default();
        let checking = on(&kept);
        std::thread::sleep(UNSEEN + TICK * 2);
        assert!(mentions(
            &kept.said(),
            "envai: checking what Claude will read"
        ));
        checking.judging("claude:haiku");
        std::thread::sleep(TICK * 3);
        let said = kept.said();
        assert!(
            mentions(&said, "asking claude:haiku about files it has not seen"),
            "{said:?}"
        );
        drop(checking);
        let said = kept.said();
        let shown = said.iter().rposition(|it| it.contains("envai:"));
        let cleared = said.iter().rposition(|it| it == "clear");
        assert!(cleared > shown, "the line is taken off: {said:?}");
        let ended = said.len();
        std::thread::sleep(TICK * 3);
        assert_eq!(kept.said().len(), ended, "nothing after it stopped");
    }

    #[test]
    fn without_a_terminal_it_is_never_shown() {
        let checking = Checking::on("Claude", None);
        std::thread::sleep(UNSEEN + TICK);
        assert!(checking.bar.is_hidden());
    }
}
