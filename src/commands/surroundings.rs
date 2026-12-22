//! What the dashboard looks at every few seconds: who is at work, the
//! quarantine, and the open codeglance board. Each is asked beside the
//! screen, as `ps`, `lsof`, `date` or codeglance may be slow to answer, and
//! handed in once it is known.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use super::coordination_repo::Repo;
use super::look::Look;
use super::{coordination, live, quarantine};
use crate::core::codeglance;
use crate::core::paths::Paths;
use crate::core::profile::Profile;
use crate::core::sessions::Live;
use crate::ui::dashboard::{Dashboard, Shelf};

/// How old what is shown may be.
const EVERY: Duration = Duration::from_secs(3);
/// How long the screen waits for the first look, and for the first after an
/// action: what was just changed is then drawn as it is now. What is not
/// known by then comes later, and keys are answered meanwhile.
const PATIENCE: Duration = Duration::from_millis(300);

/// The folder, and the codeglance to ask, where there is one.
type BoardOf = (PathBuf, Option<PathBuf>);
type Said = Result<String, String>;

pub struct Surroundings {
    live: Look<Vec<Profile>, Live>,
    shelf: Look<Shelf, Shelf>,
    board: Look<BoardOf, (PathBuf, Said)>,
    /// Nothing was handed in yet, or not since the last action.
    fresh: bool,
}

impl Surroundings {
    pub fn start(paths: &Paths) -> Self {
        let (of, config_dir) = (paths.clone(), paths.config_dir.clone());
        Self::looking(
            move |profiles| live::now(&of, &profiles),
            move |before| quarantine::shelf(&config_dir, &before),
            |(dir, program)| {
                let said = read_board(program.as_deref(), &dir);
                (dir, said)
            },
        )
    }

    fn looking(
        live: impl Fn(Vec<Profile>) -> Live + Send + 'static,
        shelf: impl Fn(Shelf) -> Shelf + Send + 'static,
        board: impl Fn(BoardOf) -> (PathBuf, Said) + Send + 'static,
    ) -> Self {
        Self {
            live: Look::start(live),
            shelf: Look::start(shelf),
            board: Look::start(board),
            fresh: true,
        }
    }

    /// What is due, asked. `program` finds the codeglance to ask, where a
    /// board is to be read.
    pub fn ask_due(&mut self, screen: &Dashboard, program: impl FnOnce() -> Option<PathBuf>) {
        if self.live.is_due(EVERY) {
            self.live.ask(screen.rows.profiles.clone());
        }
        if self.shelf.is_due(EVERY) {
            self.shelf.ask(screen.seen.quarantine.clone());
        }
        if self.board.is_idle()
            && let Some(dir) = screen.board_due(self.board.is_due(EVERY))
        {
            self.board.ask((dir, program()));
        }
    }

    /// What is known by now, handed to the screen; whether it changed what
    /// the screen shows.
    pub fn hand_in(&mut self, screen: &mut Dashboard) -> bool {
        let mut until = Instant::now();
        if std::mem::take(&mut self.fresh) {
            until += PATIENCE;
        }
        let mut changed = false;
        if let Some(live) = self.live.done(until) {
            changed |= screen.seen.live != live;
            screen.seen.live = live;
        }
        if let Some(shelf) = self.shelf.done(until) {
            changed |= screen.seen.quarantine != shelf;
            screen.seen.quarantine = shelf;
        }
        // Never waited for: an open board says that it is being read.
        if let Some((dir, said)) = self.board.done(Instant::now()) {
            screen.show_board(&dir, said);
            changed = true;
        }
        changed
    }

    /// An action may have changed any of it, the profiles too: what is
    /// still to come is dropped, and all is asked again.
    pub fn forget(&mut self) {
        self.live.forget();
        self.shelf.forget();
        self.board.forget();
        self.fresh = true;
    }
}

fn read_board(program: Option<&Path>, dir: &Path) -> Said {
    let program = program.ok_or("codeglance is not installed")?;
    codeglance::board(program, dir)
        .map(|text| coordination::annotated(text, &Repo::locate(dir), &[], &[]))
        .map_err(|error| format!("No board here: {error:#}"))
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, Sender, channel};

    use super::*;
    use crate::core::agent::AgentKind;
    use crate::core::identity::Identity;
    use crate::core::profile::Kind;
    use crate::ui::dashboard::{Board, Here, Mode};

    fn profile(home: &str) -> Profile {
        Profile {
            name: home.into(),
            agent: AgentKind::Codex,
            kind: Kind::Found,
            home: home.into(),
            identity: Identity::default(),
            record: None,
            folders: Default::default(),
            is_default: false,
        }
    }

    fn screen(homes: &[&str]) -> Dashboard {
        let profiles = homes.iter().map(|home| profile(home)).collect();
        let here = Here {
            dir: "/w".into(),
            starts: Default::default(),
        };
        Dashboard::new(profiles, here, Path::new("/h"))
    }

    fn at_work(profiles: Vec<Profile>) -> Live {
        let homes = profiles.into_iter().map(|profile| profile.home);
        homes.map(|home| (home, Vec::new())).collect()
    }

    fn told(before: Shelf) -> Shelf {
        let looks = before.last.map_or(0, |last| last.parse().unwrap());
        Shelf {
            last: Some((looks + 1).to_string()),
            ..Shelf::default()
        }
    }

    fn said((dir, program): BoardOf) -> (PathBuf, Said) {
        let said = program.map(|program| program.display().to_string());
        (dir, said.ok_or("none".into()))
    }

    fn waited(gone: &Receiver<()>) {
        let _ = gone.recv();
    }

    /// Surroundings whose `lsof` sleeps until a go on the returned sender.
    fn asleep() -> (Surroundings, Sender<()>) {
        let (go, gone) = channel();
        let live = move |profiles| {
            waited(&gone);
            at_work(profiles)
        };
        (Surroundings::looking(live, told, said), go)
    }

    /// Asks and hands in as the loop does, until `known` or for too long.
    fn until(around: &mut Surroundings, on: &mut Dashboard, known: impl Fn(&Dashboard) -> bool) {
        let end = Instant::now() + Duration::from_secs(10);
        while !known(on) {
            assert!(Instant::now() < end, "it never came");
            around.ask_due(on, || None);
            around.hand_in(on);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn homes(on: &Dashboard) -> Vec<&Path> {
        on.seen.live.keys().map(PathBuf::as_path).collect()
    }

    #[test]
    fn a_sleeping_lsof_holds_the_first_screen_a_moment_and_no_other() {
        let (mut around, go) = asleep();
        let mut on = screen(&["/a"]);
        let began = Instant::now();
        around.ask_due(&on, || None);
        assert!(around.hand_in(&mut on), "the shelf is known");
        assert!(began.elapsed() >= PATIENCE, "it was given its moment");
        assert_eq!(on.seen.quarantine.last.as_deref(), Some("1"));
        assert_eq!(homes(&on), [] as [&Path; 0]);
        let began = Instant::now();
        for _ in 0..100 {
            around.ask_due(&on, || None);
            assert!(!around.hand_in(&mut on), "nothing new to draw");
        }
        assert!(began.elapsed() < PATIENCE, "keys are answered meanwhile");
        go.send(()).unwrap();
        until(&mut around, &mut on, |on| !on.seen.live.is_empty());
        assert_eq!(homes(&on), [Path::new("/a")]);
    }

    #[test]
    fn an_answer_for_a_removed_profile_is_dropped() {
        let (mut around, go) = asleep();
        let mut on = screen(&["/a", "/gone"]);
        around.ask_due(&on, || None);
        around.hand_in(&mut on);
        on.rows.profiles.retain(|p| p.home == Path::new("/a"));
        around.forget();
        go.send(()).unwrap();
        go.send(()).unwrap();
        until(&mut around, &mut on, |on| {
            assert!(!on.seen.live.contains_key(Path::new("/gone")));
            !on.seen.live.is_empty()
        });
        assert_eq!(homes(&on), [Path::new("/a")]);
    }

    #[test]
    fn after_an_action_all_is_asked_again_and_drawn_as_it_is_now() {
        let mut around = Surroundings::looking(at_work, told, said);
        let mut on = screen(&["/a"]);
        around.ask_due(&on, || None);
        assert!(around.hand_in(&mut on));
        assert_eq!(homes(&on), [Path::new("/a")]);
        around.ask_due(&on, || None);
        assert!(!around.hand_in(&mut on), "asked just now: nothing is due");
        on.rows.profiles.push(profile("/b"));
        around.forget();
        around.ask_due(&on, || None);
        assert!(around.hand_in(&mut on));
        assert_eq!(homes(&on), [Path::new("/a"), Path::new("/b")]);
        let looks = on.seen.quarantine.last.as_deref();
        assert_eq!(looks, Some("2"), "each look is told what the last found");
    }

    #[test]
    fn what_is_as_it_was_draws_nothing() {
        let same = |_| Shelf::default();
        let mut around = Surroundings::looking(|_| Live::new(), same, said);
        let mut on = screen(&["/a"]);
        around.ask_due(&on, || None);
        assert!(!around.hand_in(&mut on));
        assert!(around.live.is_idle() && around.shelf.is_idle(), "answered");
    }

    #[test]
    fn a_board_is_asked_of_codeglance_while_open_and_shown_in_its_folder_alone() {
        let (go, gone) = channel();
        let board = move |job| {
            waited(&gone);
            said(job)
        };
        let mut around = Surroundings::looking(at_work, told, board);
        let mut on = screen(&[]);
        around.ask_due(&on, || panic!("no board is open"));
        around.hand_in(&mut on);
        let open = |on: &mut Dashboard, dir: &str| on.mode = Mode::Board(Board::of(dir.into()));
        let shown = |on: &Dashboard, words: &str| {
            let mut open = Mode::Board(Board::of("/new".into()));
            if let Mode::Board(board) = &mut open {
                board.said = Some(Ok(words.into()));
            }
            on.mode == open
        };
        open(&mut on, "/old");
        around.ask_due(&on, || Some("/bin/one".into()));
        assert!(
            !around.hand_in(&mut on),
            "it is being read, and not waited for"
        );
        open(&mut on, "/new");
        around.ask_due(&on, || panic!("one question at a time"));
        go.send(()).unwrap();
        go.send(()).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while !shown(&on, "/bin/two") {
            assert!(Instant::now() < end && !shown(&on, "/bin/one"));
            around.ask_due(&on, || Some("/bin/two".into()));
            around.hand_in(&mut on);
            std::thread::sleep(Duration::from_millis(5));
        }
        around.ask_due(&on, || panic!("read just now"));
    }

    #[test]
    fn without_codeglance_the_board_says_so() {
        let said = read_board(None, Path::new("/w"));
        assert_eq!(said, Err("codeglance is not installed".into()));
    }
}
