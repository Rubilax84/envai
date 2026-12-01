use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};

use super::app::App;
use super::{InitArgs, config, doctor, init, login, remove, run as launch, update};
use crate::core::account::{self, Account};
use crate::core::config::Key;
use crate::core::nest::Nest;
use crate::ui::dashboard::{Action, Dashboard, Folder};

const TICK: Duration = Duration::from_millis(120);

type Answer = (PathBuf, Account);

pub fn run(app: &App) -> Result<()> {
    if !std::io::stdin().is_terminal() {
        bail!("the dashboard needs a terminal. See claude-nest --help for the commands")
    }
    let here = app.here().ok();
    let mut board = Dashboard::new(folders(app)?, here.as_ref().map(Nest::root), app.home());
    let (ask, answers) = channel();
    ask_accounts(app, &board, &ask);
    let mut terminal = ratatui::init();
    let result = session(app, &mut terminal, &mut board, &ask, &answers);
    ratatui::restore();
    result
}

fn session(
    app: &App,
    terminal: &mut DefaultTerminal,
    board: &mut Dashboard,
    ask: &Sender<Answer>,
    answers: &Receiver<Answer>,
) -> Result<()> {
    loop {
        for (root, account) in answers.try_iter() {
            board.set_account(&root, account);
        }
        terminal.draw(|frame| board.draw(frame))?;
        let Some(action) = next_action(board)? else {
            continue;
        };
        if action == Action::Quit {
            return Ok(());
        }
        let outcome = if takes_terminal(&action) {
            outside(terminal, || carry_out(app, &action))?
        } else {
            carry_out(app, &action)
        };
        board.reload(folders(app)?);
        board.message = Some(outcome.map_err(|error| format!("{error:#}")));
        if takes_terminal(&action) {
            ask_accounts(app, board, ask);
        }
    }
}

fn next_action(board: &mut Dashboard) -> Result<Option<Action>> {
    if !event::poll(TICK)? {
        return Ok(None);
    }
    let Event::Key(key) = event::read()? else {
        return Ok(None);
    };
    if key.kind != KeyEventKind::Press {
        return Ok(None);
    }
    if key.modifiers.contains(KeyModifiers::CONTROL) {
        return Ok((key.code == KeyCode::Char('c')).then_some(Action::Quit));
    }
    Ok(board.press(key.code))
}

fn takes_terminal(action: &Action) -> bool {
    !matches!(
        action,
        Action::Quit | Action::Confine(..) | Action::Base(..)
    )
}

/// Gives the terminal to another program and takes it back.
fn outside(
    terminal: &mut DefaultTerminal,
    work: impl FnOnce() -> Result<String>,
) -> Result<Result<String>> {
    ratatui::restore();
    let outcome = work();
    *terminal = ratatui::init();
    terminal.clear()?;
    Ok(outcome)
}

fn carry_out(app: &App, action: &Action) -> Result<String> {
    match action {
        Action::Quit => Ok(String::new()),
        Action::Open(root) => {
            launch::spawn(app, &Nest::at(root), root, &[])?;
            Ok("Back from Claude".into())
        }
        Action::SignIn(root) => login::sign_in(app, &Nest::at(root)).map(|()| "Signed in".into()),
        Action::SignOut(root) => {
            login::sign_out(app, &Nest::at(root)).map(|()| "Signed out".into())
        }
        Action::Update(root) => {
            update::run(app, &Nest::at(root)).map(|()| "Claude is up to date".into())
        }
        Action::Confine(root, on) => {
            config::set(
                app,
                &Nest::at(root),
                Key::Confine,
                if *on { "on" } else { "off" },
            )?;
            Ok("From the next start of Claude".into())
        }
        Action::Base(root, base) => {
            config::set(app, &Nest::at(root), Key::Base, base)?;
            Ok("From the next start of Claude".into())
        }
        Action::Doctor(root) => {
            let outcome = doctor::run(app, &Nest::at(root));
            wait_for_enter()?;
            outcome.map(|()| "All is well".into())
        }
        Action::Remove(root) => remove::remove(app, &Nest::at(root)),
        Action::Add => {
            init::run(app, InitArgs::default())?;
            Ok("Claude is in this folder".into())
        }
    }
}

fn wait_for_enter() -> Result<()> {
    println!("\nPress Enter to go back");
    std::io::stdin()
        .read_line(&mut String::new())
        .context("cannot read the key")?;
    Ok(())
}

fn folders(app: &App) -> Result<Vec<Folder>> {
    let nests = app.store.load()?.nests;
    Ok(nests
        .into_iter()
        .map(|(root, record)| Folder {
            root,
            record,
            account: None,
        })
        .collect())
}

/// Each folder's Claude takes most of a second to answer, so nobody waits.
fn ask_accounts(app: &App, board: &Dashboard, ask: &Sender<Answer>) {
    for folder in &board.folders {
        let (root, record) = (folder.root.clone(), folder.record.clone());
        let (paths, ask) = (app.paths.clone(), ask.clone());
        std::thread::spawn(move || {
            let account = answer(&root, &record, &paths);
            let _ = ask.send((root, account));
        });
    }
}

fn answer(
    root: &Path,
    record: &crate::core::registry::Record,
    paths: &crate::core::paths::Paths,
) -> Account {
    account::read(&Nest::at(root), record, paths).unwrap_or_default()
}
