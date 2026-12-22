//! Every screen of the dashboard, cell for cell as it was last agreed on: a
//! change that means to leave the look alone is held to it here. Each depth of
//! colour is drawn twice: handed to the dashboard, and found out from a
//! terminal that says it of itself, in a process of its own.

mod boards;
mod kept;
mod picture;

use std::process::{Command, Stdio};

extern crate envai;
use envai::ui::dashboard::{Depth, Look, SKINS};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

/// Tells a process started here which pictures it is to be like.
const DEPTH: &str = "ENVAI_GOLDENS_DEPTH";
const ONE_DEPTH: &str = "the_screens_in_the_colours_of_this_terminal";

/// A terminal of one depth of colour.
struct Shows {
    kept_as: &'static str,
    depth: Depth,
    /// What such a terminal says of itself.
    says: &'static [(&'static str, &'static str)],
}

const TERMINALS: [Shows; 3] = [
    Shows {
        kept_as: "true",
        depth: Depth::True,
        says: &[("COLORTERM", "truecolor")],
    },
    Shows {
        kept_as: "256",
        depth: Depth::Indexed,
        says: &[],
    },
    Shows {
        kept_as: "none",
        depth: Depth::None,
        says: &[("COLORTERM", "truecolor"), ("NO_COLOR", "1")],
    },
];

/// What is not as kept under the name `kept_as`, drawn in `depth`.
fn differences(kept_as: &str, depth: Depth) -> Vec<String> {
    console::set_colors_enabled(false);
    let place = boards::Place::new();
    let boards = boards::ALL.iter();
    let checked = boards.map(|board| {
        let sizes = board.sizes.iter();
        let drawn = sizes.map(|&(width, height)| {
            let mut dashboard = (board.make)(&place);
            dashboard.wear(Look::new(SKINS, SKINS[0], depth));
            let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
            terminal.draw(|frame| dashboard.draw(frame)).unwrap();
            let picture = picture::of(terminal.backend().buffer());
            format!("== {width}x{height}\n{picture}")
        });
        kept::check(board.name, kept_as, &drawn.collect::<String>())
    });
    checked.filter_map(Result::err).collect()
}

#[test]
fn every_screen_is_as_kept_in_each_depth_it_is_handed() {
    if kept::renewing() {
        return;
    }
    for terminal in TERMINALS {
        let wrong = differences(terminal.kept_as, terminal.depth);
        assert!(wrong.is_empty(), "{}", kept::verdict(&wrong));
    }
}

#[test]
fn every_screen_is_as_kept_in_a_terminal_of_each_depth() {
    let this = std::env::current_exe().unwrap();
    let runs = TERMINALS.map(|terminal| {
        let run = Command::new(&this)
            .args(["--ignored", "--exact", ONE_DEPTH])
            .env_remove("COLORTERM")
            .env_remove("NO_COLOR")
            .envs(terminal.says.iter().copied())
            .env(DEPTH, terminal.kept_as)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn();
        run.unwrap()
    });
    for run in runs {
        let done = run.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&done.stdout);
        assert!(
            done.status.success() && said.contains("1 passed"),
            "{said}{}",
            String::from_utf8_lossy(&done.stderr)
        );
    }
}

#[test]
#[ignore = "started by the test of each depth, which says which one"]
fn the_screens_in_the_colours_of_this_terminal() {
    let kept_as = std::env::var(DEPTH).expect("run without --ignored");
    let wrong = differences(&kept_as, Depth::here());
    assert!(wrong.is_empty(), "{}", kept::verdict(&wrong));
}

#[test]
fn every_file_is_of_a_screen_that_is_drawn() {
    if kept::renewing() {
        return;
    }
    let boards: Vec<_> = boards::ALL.iter().map(|board| board.name).collect();
    let strays = kept::strays(&boards, &TERMINALS.map(|terminal| terminal.kept_as));
    assert!(strays.is_empty(), "{strays:?}");
}
