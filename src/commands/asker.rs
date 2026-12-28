//! `envai asker`: which outside program may ask the person where envai has no
//! terminal. Letting one, and taking it back, is for a person at the terminal
//! alone: never through a program let before.

use std::path::{Path, PathBuf};

use anyhow::Result;
use clap::Subcommand;

use super::app::App;
use super::ask::a_person;
use crate::core::asker::{self, Asker, Offered};
use crate::core::fsutil::tilde;
use crate::core::scan::escaped;

const NOT_A_PERSON: &str = "who may ask you in envai's place is chosen by a person at the terminal; an agent cannot do it. \
     Run it in your own terminal";

#[derive(Subcommand)]
pub enum AskerVerb {
    /// Let a program ask, after a yes; envai keeps a copy of its own of it
    On { path: PathBuf },
    /// Let none ask
    Off,
}

pub fn run(app: &App, what: Option<AskerVerb>) -> Result<()> {
    let config_dir = &app.paths.config_dir;
    match what {
        None => println!("{}", status(Asker::load(config_dir).as_ref(), app.home())),
        Some(AskerVerb::On { path }) => on(app, &app.cwd.join(path))?,
        Some(AskerVerb::Off) => {
            a_person(NOT_A_PERSON)?;
            println!("{}", off(asker::remove(config_dir)?));
        }
    }
    Ok(())
}

fn on(app: &App, program: &Path) -> Result<()> {
    a_person(NOT_A_PERSON)?;
    let offered = Offered::read(program)?;
    let name = shown(offered.from(), app.home());
    println!(
        "{name}\n  would show you what envai asks, and what it answers counts as your word: it can put back \
         what the watch moved, and have a file trusted that keeps an agent from starting"
    );
    let yes = cliclack::confirm(format!("Let {name} ask you in envai's place?"))
        .initial_value(false)
        .interact()?;
    if !yes {
        println!("Nothing was changed");
        return Ok(());
    }
    offered.enroll(&app.paths.config_dir)?;
    println!(
        "{name} may ask you now. Once it has changed, let it again. To take it back: envai asker off"
    );
    Ok(())
}

fn shown(path: &Path, home: &Path) -> String {
    escaped(&tilde(path, home))
}

fn status(asker: Option<&Asker>, home: &Path) -> String {
    let Some(asker) = asker else {
        return "No program may ask you in envai's place: envai asks at the terminal alone".into();
    };
    let from = shown(asker.from(), home);
    match asker.is_as_let() {
        true => format!("envai asks through its copy of {from} where it has no terminal"),
        false => format!(
            "envai's copy of {from} is not as you let it, so it is not asked: envai asker on {from}"
        ),
    }
}

fn off(was: bool) -> &'static str {
    match was {
        true => "No program may ask you in envai's place any more",
        false => "No program could: nothing was changed",
    }
}
