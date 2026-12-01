mod app;
mod config;
mod dashboard;
mod doctor;
mod init;
mod login;
mod remove;
mod run;
mod show;
mod update;

use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};

use crate::core::shell::Shell;
use app::App;

#[derive(Parser)]
#[command(
    name = "claude-nest",
    version,
    about = "Claude Code installed into one folder, with a login, skills and rules that work only there",
    after_help = "Run it without a command for the dashboard."
)]
pub struct Cli {
    #[command(subcommand)]
    command: Option<Verb>,
}

#[derive(Subcommand)]
enum Verb {
    /// Install Claude into this folder and sign in
    Init(InitArgs),
    /// Run the folder's Claude; everything after -- goes to it
    Run {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    /// Sign in to the folder's Claude
    Login,
    /// Sign out of the folder's Claude
    Logout,
    /// Show this folder
    Status {
        #[arg(long)]
        json: bool,
    },
    /// Show every folder
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show or change this folder's settings
    Config {
        key: Option<String>,
        value: Option<String>,
    },
    /// Install the newest Claude of the folder's channel
    Update,
    /// Check that the folder is still sealed
    Doctor,
    /// Sign out and move the folder's Claude to the Trash
    Remove {
        #[arg(long, short)]
        yes: bool,
    },
    /// Print what makes `claude` folder-aware; init, login and update set it up
    Shell { shell: String },
    /// Print the nested folder you are in, or fail
    Which {
        #[arg(long, short)]
        quiet: bool,
    },
}

#[derive(Args, Default)]
pub struct InitArgs {
    /// The folder, by default the one you are in
    pub folder: Option<PathBuf>,
    /// Folder with shared skills, agents, commands, rules, CLAUDE.md and settings.json
    #[arg(long)]
    pub base: Option<String>,
    /// stable, latest, or a version such as 2.1.330
    #[arg(long)]
    pub channel: Option<String>,
    /// Keep Claude's file access inside the folder
    #[arg(long)]
    pub confine: bool,
    /// Ask nothing: take the defaults for what is not given
    #[arg(long, short)]
    pub yes: bool,
    /// Do not sign in now
    #[arg(long)]
    pub no_login: bool,
}

pub fn dispatch(cli: Cli) -> Result<()> {
    let app = App::new()?;
    match cli.command {
        None if std::io::stdout().is_terminal() => dashboard::run(&app),
        None => show::list(&app, false),
        Some(Verb::Init(args)) => init::run(&app, args),
        Some(Verb::Run { args }) => run::exec(&app, &args),
        Some(Verb::Login) => login::run(&app, &app.here()?),
        Some(Verb::Logout) => login::sign_out(&app, &app.here()?),
        Some(Verb::Status { json }) => show::status(&app, json),
        Some(Verb::List { json }) => show::list(&app, json),
        Some(Verb::Config { key, value }) => config::run(&app, key, value),
        Some(Verb::Update) => update::run(&app, &app.here()?),
        Some(Verb::Doctor) => doctor::run(&app, &app.here()?),
        Some(Verb::Remove { yes }) => remove::run(&app, &app.here()?, yes),
        Some(Verb::Shell { shell }) => {
            print!("{}", Shell::parse(&shell)?.hook());
            Ok(())
        }
        Some(Verb::Which { quiet }) => show::which(&app, quiet),
    }
}
