mod app;
mod ask;
mod codeglance;
mod codeglance_newer;
mod codeglance_weeks;
mod complete;
mod config;
mod dashboard;
mod deadlines;
mod doctor;
mod github;
mod group;
mod ide;
mod init;
mod install;
mod login;
mod outside;
mod profile;
mod recall;
mod recall_tune;
mod remote;
mod remove;
mod run;
mod show;
mod uninstall;
mod update;
mod upgrade;
mod why;

use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, Parser, Subcommand};

use crate::core::agent::AgentKind;
use crate::core::os::THIS_COMPUTER;
use crate::core::shell::{CANNOT_TELL, Shell};
use app::App;

#[derive(Parser)]
#[command(
    name = "envai",
    version,
    about = format!(
        "Which Claude, Codex or Antigravity works in which folder: every login on {THIS_COMPUTER}, kept apart"
    ),
    after_help = "Run it without a command for the dashboard."
)]
pub struct Cli {
    #[command(subcommand)]
    command: Option<Verb>,
}

#[derive(Subcommand)]
enum Verb {
    /// Show every profile, its account and its folders
    #[command(visible_alias = "ls")]
    List {
        #[arg(long)]
        json: bool,
    },
    /// Show what claude starts in this folder, and why
    Current,
    /// Use a profile in this folder
    Use {
        profile: Option<String>,
        /// The folder, by default the one you are in
        folder: Option<PathBuf>,
    },
    /// Stop using a profile in this folder
    Unuse { folder: Option<PathBuf> },
    /// Make a new profile and sign in
    Add(AddArgs),
    /// Give a profile another name
    Alias { old: String, new: String },
    /// Show or choose the profile for everywhere else
    Default {
        profile: Option<String>,
        /// Whose default is shown: claude, codex or agy
        #[arg(long, default_value = "claude")]
        agent: AgentKind,
    },
    /// Install Claude into this folder, with a login nothing else can use
    Init(InitArgs),
    /// Run the folder's Claude; everything after -- goes to it
    Run {
        #[arg(long)]
        profile: Option<String>,
        /// The agent to start: claude, codex or agy
        #[arg(long, default_value = "claude")]
        agent: AgentKind,
        /// An editor started this, and the first argument is its own Claude
        #[arg(long, hide = true)]
        ide: bool,
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        args: Vec<OsString>,
    },
    /// Sign in to a profile, by default the folder's
    Login { profile: Option<String> },
    /// Sign out of a profile, by default the folder's
    Logout { profile: Option<String> },
    /// Show one profile closely, by default the folder's
    Status {
        profile: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Show or change the settings of a profile, by default the folder's
    Config {
        #[arg(long)]
        profile: Option<String>,
        key: Option<String>,
        value: Option<String>,
    },
    /// Folders that belong together: a confined session in one may use the others
    Group(GroupArgs),
    /// Install the newest Claude of a profile's channel, or another version
    Update {
        profile: Option<String>,
        /// usual (the one plain claude is), stable, latest, or a version such as 2.1.330
        #[arg(long)]
        to: Option<String>,
    },
    /// Say whether Claude may read and change a path here, and what decides it
    Why {
        /// The file or the folder; it need not be there yet
        path: String,
        #[arg(long)]
        profile: Option<String>,
    },
    /// Give a profile a GitHub login of its own, which only its Claude uses
    Github {
        #[arg(long)]
        profile: Option<String>,
        /// Forget the profile's GitHub login
        #[arg(long)]
        logout: bool,
    },
    /// Make VS Code and the like start the Claude of the folder they have open
    Ide {
        /// Let them start their own Claude again
        #[arg(long)]
        undo: bool,
    },
    /// Give a profile's agent codeglance (a code map and a board the agents
    /// of a folder share), take it away, or show which have it
    Codeglance {
        /// on or off; without it, which profiles have it
        #[arg(value_parser = ["on", "off"])]
        state: Option<String>,
        /// The profile, by default the one that starts here
        profile: Option<String>,
    },
    /// Bring the newest envai itself
    Upgrade,
    /// Show the versions of Claude on this Mac and who uses them
    Versions,
    /// Install claude@<version> (or @stable, @latest) into envai's store, or codex, agy, codeglance
    Install { program: String },
    /// Delete claude@<version> from envai's store, or take codex, agy, codeglance away
    Uninstall {
        #[arg(value_name = "PROGRAM")]
        installed: String,
        #[arg(long, short)]
        yes: bool,
    },
    /// Show the newest claude, codex, agy and codeglance out, and which this Mac has
    #[command(name = "ls-remote")]
    LsRemote {
        #[arg(id = "names", value_name = "PROGRAM")]
        program: Option<String>,
    },
    /// Check that a profile works and nothing else can use it
    Doctor { profile: Option<String> },
    /// Sign out and move a profile to the Trash
    #[command(visible_alias = "rm")]
    Remove {
        profile: Option<String>,
        #[arg(long, short)]
        yes: bool,
    },
    /// Print what makes `claude` folder-aware; envai sets it up by itself
    #[command(hide = true)]
    Shell { shell: String },
    /// Search earlier Claude sessions of this account by their words
    Recall(RecallArgs),
    /// Print what Tab offers; the shells ask it
    #[command(hide = true)]
    Complete {
        #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
        words: Vec<String>,
    },
    /// Print the folder whose Claude starts here, or fail
    #[command(hide = true)]
    Which {
        #[arg(long, short)]
        quiet: bool,
        #[arg(long, default_value = "claude")]
        agent: AgentKind,
    },
}

#[derive(Args)]
pub struct AddArgs {
    pub name: String,
    /// Whose profile it is: claude, codex or agy
    #[arg(long, default_value = "claude")]
    pub agent: AgentKind,
    /// Folder with shared skills, agents, commands, rules, CLAUDE.md and settings.json
    #[arg(long)]
    pub base: Option<String>,
    /// Do not sign in now
    #[arg(long)]
    pub no_login: bool,
}

#[derive(Args)]
pub struct RecallArgs {
    /// Words to search for: a command, a path, a number, a decision
    pub query: Vec<String>,
    /// Maximum number of hits to show
    #[arg(long, default_value_t = crate::core::recall::DEFAULT_LIMIT)]
    pub limit: usize,
    /// Search every project folder of this account, not only this folder
    #[arg(long)]
    pub everywhere: bool,
    /// Print one or more entries whole (`<session>#<n>` or `<session>:<agent>#<n>`)
    #[arg(long, value_name = "ADDRESS", num_args = 1..)]
    pub show: Vec<String>,
    /// One session's latest entries (its id, or the first 6 or more characters
    /// of it); with words, search that session only
    #[arg(long, value_name = "ID", conflicts_with_all = ["show", "everywhere"])]
    pub session: Option<String>,
    /// The session that made a commit and the entries that explain why (its
    /// hash or 7 to 40 digits of it); no words, no --session
    #[arg(long, value_name = "SHA")]
    pub commit: Option<String>,
    /// Turn recall after a compaction on or off for a Claude profile
    #[arg(long, value_parser = ["on", "off"], value_name = "STATE")]
    pub set: Option<String>,
    /// The profile for --set, by default the folder's
    #[arg(long)]
    pub profile: Option<String>,
    /// Download the model that reorders hits by meaning (macOS, 113 MB)
    #[arg(long)]
    pub get_model: bool,
    /// Fine-tune that model on your own sessions, on this Mac; kept only if it finds more
    #[arg(long, conflicts_with_all = ["get_model", "untune", "show", "session", "commit", "set"])]
    pub tune: bool,
    /// Switch back to the model recall used before the last --tune
    #[arg(long, conflicts_with_all = ["get_model", "show", "session", "commit", "set"])]
    pub untune: bool,
    /// Agree to --tune without being asked
    #[arg(long, requires = "tune")]
    pub yes: bool,
    /// Read one Claude Code event on stdin and print any answer on stdout
    #[arg(long, hide = true)]
    pub event: bool,
}

#[derive(Args)]
pub struct GroupArgs {
    /// Its name; without one, every group is shown
    #[arg(value_name = "NAME")]
    pub group: Option<String>,
    /// The folders Claude may change; with none, the group is shown
    pub folders: Vec<String>,
    /// A folder it may only read; can be given several times
    #[arg(long)]
    pub read: Vec<String>,
    /// Forget the group
    #[arg(long, requires = "group", conflicts_with_all = ["folders", "read"])]
    pub remove: bool,
    #[arg(long)]
    pub profile: Option<String>,
}

#[derive(Args, Default)]
pub struct InitArgs {
    /// The folder, by default the one you are in
    pub folder: Option<PathBuf>,
    /// Folder with shared skills, agents, commands, rules, CLAUDE.md and settings.json
    #[arg(long)]
    pub base: Option<String>,
    /// usual (the one plain claude is), stable, latest, or a version such as 2.1.330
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
    let app = match (App::new(), &cli.command) {
        (Err(_), Some(Verb::Which { quiet: true, .. })) => std::process::exit(CANNOT_TELL),
        (Err(_), Some(Verb::Recall(args))) if args.event => return Ok(()),
        (app, _) => app?,
    };
    match cli.command {
        None if std::io::stdout().is_terminal() => dashboard::run(&app),
        None => show::list(&app, false),
        Some(Verb::List { json }) => show::list(&app, json),
        Some(Verb::Current) => show::current(&app),
        Some(Verb::Use { profile, folder }) => profile::choose(&app, profile, folder),
        Some(Verb::Unuse { folder }) => profile::unuse(&app, folder),
        Some(Verb::Add(args)) => profile::add(&app, args),
        Some(Verb::Alias { old, new }) => profile::alias(&app, &old, &new),
        Some(Verb::Default { profile, agent }) => profile::default(&app, profile.as_deref(), agent),
        Some(Verb::Init(args)) => init::run(&app, args),
        Some(Verb::Run {
            profile,
            agent,
            ide,
            args,
        }) => {
            if !agent.agent().is_managed() {
                return outside::exec(&app, agent, profile.as_deref(), &args);
            }
            let start = match ide {
                true => run::for_ide(&args),
                false => run::typed(&args),
            };
            run::exec(&app, profile.as_deref(), start)
        }
        Some(Verb::Login { profile }) => match app.unmanaged(profile.as_deref())? {
            Some(other) => outside::login(&app, &other),
            None => login::run(&app, &app.target(profile.as_deref())?),
        },
        Some(Verb::Logout { profile }) => match app.unmanaged(profile.as_deref())? {
            Some(other) => outside::logout(&app, &other),
            None => login::sign_out(&app, &app.told(profile.as_deref())?),
        },
        Some(Verb::Status { profile, json }) => match app.unmanaged(profile.as_deref())? {
            Some(other) => outside::status(&app, &other, json),
            None => show::status(&app, profile.as_deref(), json),
        },
        Some(Verb::Config {
            profile,
            key,
            value,
        }) => config::run(&app, app.target(profile.as_deref())?, key, value),
        Some(Verb::Group(args)) => group::run(&app, args),
        Some(Verb::Update { profile, to }) => {
            update::run(&app, &app.target(profile.as_deref())?, to.as_deref())
        }
        Some(Verb::Why { profile, path }) => why::run(&app, profile.as_deref(), &path),
        Some(Verb::Github { profile, logout }) => {
            github::run(&app, &app.target(profile.as_deref())?, logout)
        }
        Some(Verb::Ide { undo }) => ide::run(&app, undo),
        Some(Verb::Codeglance { state, profile }) => {
            codeglance::run(&app, state.as_deref(), profile.as_deref())
        }
        Some(Verb::Upgrade) => upgrade::run(&app),
        Some(Verb::Versions) => show::versions(&app),
        Some(Verb::Install { program }) => install::run(&app, &program),
        Some(Verb::Uninstall { installed, yes }) => uninstall::run(&app, &installed, yes),
        Some(Verb::LsRemote { program }) => remote::run(&app, program.as_deref()),
        Some(Verb::Doctor { profile }) => doctor::run(&app, profile.as_deref()),
        Some(Verb::Recall(args)) => recall::run(&app, args),
        Some(Verb::Remove { profile, yes }) => remove::run(&app, profile.as_deref(), yes),
        Some(Verb::Shell { shell }) => {
            let shell = Shell::parse(&shell)?;
            print!("{}{}", shell.hook(), shell.tab());
            Ok(())
        }
        Some(Verb::Complete { words }) => {
            complete::run(&app, &words);
            Ok(())
        }
        Some(Verb::Which { quiet, agent }) => show::which(&app, quiet, agent),
    }
}
