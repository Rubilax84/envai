mod app;
mod approval;
mod ask;
mod asker;
mod autorun;
mod before;
pub mod closed_pipe;
mod codeglance;
mod codeglance_approval;
mod codeglance_newer;
mod codeglance_weeks;
mod complete;
mod config;
mod coordination;
mod coordination_repo;
mod copy;
mod dashboard;
mod deadlines;
mod doctor;
mod earlier;
mod exposure;
mod gh_config;
mod github;
mod group;
mod guard;
mod help;
mod holding;
mod hooked;
mod ide;
mod init;
mod install;
mod limits;
mod live;
mod local_zone;
mod login;
mod look;
mod outside;
mod profile;
mod quarantine;
mod quoted_words;
mod recall;
mod recall_args;
mod recall_tune;
mod recent_talks;
mod remote;
mod remove;
mod review;
mod room;
mod room_disclosed;
mod room_limits;
mod room_review;
mod room_server;
mod room_signals;
mod room_start;
mod room_watch;
mod rooms_watch;
mod run;
mod scan;
mod sealed;
mod servers;
mod show;
mod skills;
mod skin;
mod strict;
mod surroundings;
mod uninstall;
mod update;
mod upgrade;
mod usage;
mod watch;
mod why;

use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::PathBuf;

use anyhow::Result;
use clap::{Args, CommandFactory, FromArgMatches, Parser, Subcommand};

use crate::core::agent::AgentKind;
use crate::core::asking;
use crate::core::shell::{CANNOT_TELL, Shell};
use app::App;
pub use recall_args::RecallArgs;

#[derive(Parser)]
#[command(
    name = "envai",
    version,
    about,
    after_help = "Run it without a command for the dashboard."
)]
pub struct Cli {
    #[command(subcommand)]
    command: Option<Verb>,
}

/// The command line, read as `Cli::parse` reads it, with the top-level
/// help listing the commands in sections and a quoted search kept as words.
pub fn parse() -> Cli {
    let mut cmd = help::grouped(Cli::command(), help::SECTIONS);
    let args = quoted_words::kept_as_words(std::env::args_os().collect());
    let mut matches = cmd
        .try_get_matches_from_mut(args)
        .unwrap_or_else(|error| error.exit());
    Cli::from_arg_matches_mut(&mut matches).unwrap_or_else(|error| error.format(&mut cmd).exit())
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
        /// Whose default is shown: claude (when left out), codex or agy.
        /// With a profile, it must be that profile's own agent
        #[arg(long)]
        agent: Option<AgentKind>,
    },
    /// Compare usage and limits for all profiles: Claude's asked of each
    /// profile's own Claude Code, Antigravity's of agy itself, Codex's read
    /// from local files
    Limits {
        #[arg(long)]
        json: bool,
        #[arg(long)]
        agent: Option<AgentKind>,
    },
    /// Extract likely decisions, agreements and reasons from masked session messages
    Memory(recall::MemoryArgs),
    /// Check active Codeglance claims for overlapping files or planned edits
    Conflicts {
        /// Paths relative to the repository root
        path: Vec<PathBuf>,
        #[arg(long)]
        json: bool,
    },
    /// Set up a folder with a private Claude login or an existing agent profile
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
    /// Update a profile's Claude to the newest of its channel, or to another
    /// version (envai itself: upgrade)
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
    /// Tell a profile's agent to ask you before it acts outside its sandbox
    /// (Codex), or show which profiles do
    Approval {
        /// ask or usual (the agent's own default); without it, what each says
        #[arg(value_parser = asking::WORDS)]
        setting: Option<String>,
        /// The profile, by default the one that starts here
        profile: Option<String>,
    },
    /// Show the skins of the dashboard, or choose the one it wears
    Skin {
        /// Its name; without it, all of them and which one is worn
        #[arg(value_name = "NAME")]
        skin: Option<String>,
    },
    /// Bring the newest envai itself
    Upgrade,
    /// Show the Claude versions installed on this Mac and who uses them
    /// (the released ones: ls-remote)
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
    /// Show the newest released claude, codex, agy and codeglance, beside what
    /// this Mac has
    #[command(name = "ls-remote")]
    LsRemote {
        #[arg(id = "names", value_name = "PROGRAM")]
        program: Option<String>,
    },
    /// Check that a profile works and nothing else can use it
    Doctor { profile: Option<String> },
    /// Look through what an agent reads as instructions for what could make
    /// it harm you; an agent is not started while a danger is left
    Scan {
        /// The agent: claude, codex or agy (by default the profile's, or claude)
        agent: Option<AgentKind>,
        #[arg(long)]
        profile: Option<String>,
        /// Trust files as they are now, after you looked at them, or what
        /// stops a start in a folder, such as a plugin's; asks at the terminal
        #[arg(long, value_name = "PATH", num_args = 1.., conflicts_with_all = ["agent", "profile"])]
        trust: Vec<PathBuf>,
        /// Asked by the shell before it starts an agent envai uses no profile
        /// for: fails, and the agent is not started, on a danger or an error
        #[arg(long, hide = true, conflicts_with_all = ["profile", "trust", "judge", "trusted", "judge_preview"])]
        guard: bool,
        /// Ask a small model for a second opinion on every file not judged yet
        /// (set the judge with envai config scan-judge; auto where it is off)
        #[arg(long, conflicts_with = "trust")]
        judge: bool,
        /// List the files trusted, when each was, and whether each is still
        /// as it was trusted
        #[arg(long, conflicts_with_all = ["agent", "profile", "trust", "judge", "judge_preview"])]
        trusted: bool,
        /// Show what a judge would be sent of a file the agent reads here,
        /// and ask none
        #[arg(long, value_name = "FILE", conflicts_with_all = ["trust", "judge"])]
        judge_preview: Option<PathBuf>,
        /// With --guard: what the agent is started with, read for the
        /// folders and files it names
        #[arg(last = true, hide = true)]
        args: Vec<OsString>,
    },
    /// Read what the agents load by themselves whenever it changes, and move
    /// away what could make them harm you
    #[command(args_conflicts_with_subcommands = true)]
    Watch {
        /// Print the watch and its quarantine as JSON, for another program
        #[arg(long, conflicts_with = "run")]
        json: bool,
        #[command(subcommand)]
        what: Option<watch::WatchVerb>,
        /// One run, as the system starts it
        #[arg(long, hide = true)]
        run: bool,
        /// With --run: say what it would do, and do nothing
        #[arg(long, hide = true, requires = "run")]
        dry: bool,
    },
    /// Let another program ask you in envai's place where there is no
    /// terminal, or show which one may
    ///
    /// Such a program shows you what `envai watch restore` asks and brings
    /// your answer back, and shows the watch's notices. envai runs a copy of
    /// its own of it, made as you say yes. An answer it gives counts as
    /// yours, so let only one that you trust with that.
    Asker {
        #[command(subcommand)]
        what: Option<asker::AskerVerb>,
    },
    /// Let an agent work in a copy of the project, then look at what it changed
    /// and take it or drop it
    Copy {
        #[command(subcommand)]
        verb: copy::CopyVerb,
    },
    /// Let agents discuss a topic in turns in a room, until they agree
    Room {
        #[command(subcommand)]
        verb: room::RoomVerb,
    },
    /// Keep a journal of what agents are about to run that the scan's rules
    /// would mind; nothing is asked or stopped
    ///
    /// `envai guard on` puts a hook in the settings of a profile's agent.
    /// Before each command and each change of a file it notes what the rules
    /// find, secrets masked, in envai's own folder. `envai guard` shows how
    /// often it would have been worth a question, and for what.
    Guard(guard::GuardArgs),
    /// Go over what the agents of earlier sessions ran, by the same rules
    ///
    /// It reads the transcripts `envai recall` may read here, and shows
    /// commands with their secrets masked, never what they printed.
    Review(review::ReviewArgs),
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
    /// Search earlier Claude, Codex and Antigravity sessions of this account by their words
    ///
    /// The profile searched is the one CLAUDE_CONFIG_DIR names, else the one
    /// this folder uses (`envai use`), else the default; the first line of
    /// the output says which, and why. Other profiles of the same account are
    /// searched with it, never another account's.
    Recall(RecallArgs),
    /// Print one packet to go on with a session another agent left
    ///
    /// The session is the one named, else the newest of this folder, read
    /// under recall's account boundary. The packet says what the person
    /// asked last, why the session stopped (a usage limit, an error, a
    /// compaction or Esc) when its transcript says, the files it changed,
    /// `git status` and `git diff --stat` of the folder now, its last
    /// commands and how each ended, and the repository's codeglance board
    /// where codeglance is installed. All of it is masked, and cut at
    /// --max-bytes.
    ///
    /// Example: envai handoff > handoff.md, then give the new agent that file.
    Handoff(recall::HandoffArgs),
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
    /// Bind an existing profile instead of creating a private Claude login
    #[arg(long, conflicts_with_all = ["base", "channel", "confine", "no_login"])]
    pub profile: Option<String>,
    /// Show the planned setup without changing anything
    #[arg(long)]
    pub preview: bool,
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
    // Before anything that can fail: an agent waits for the answer.
    if let Some(Verb::Guard(guard::GuardArgs {
        event: Some(agent), ..
    })) = &cli.command
    {
        guard::event(*agent);
        return Ok(());
    }
    let app = match (App::new(), &cli.command) {
        (Err(_), Some(Verb::Which { quiet: true, .. })) => std::process::exit(CANNOT_TELL),
        (Err(_), Some(Verb::Recall(args))) if args.event => return Ok(()),
        (app, _) => app?,
    };
    match cli.command {
        None if std::io::stdout().is_terminal() => dashboard::run(&app),
        None => show::list(&app, false),
        Some(Verb::List { json }) => show::list(&app, json),
        Some(Verb::Limits { json, agent }) => usage::run(&app, agent, json),
        Some(Verb::Memory(args)) => recall::memory(&app, args),
        Some(Verb::Conflicts { path, json }) => coordination::run(&app, &path, json),
        Some(Verb::Current) => show::current(&app),
        Some(Verb::Use { profile, folder }) => profile::choose(&app, profile, folder),
        Some(Verb::Unuse { folder }) => profile::unuse(&app, folder),
        Some(Verb::Add(args)) => profile::add(&app, args),
        Some(Verb::Alias { old, new }) => profile::alias(&app, &old, &new),
        Some(Verb::Default { profile, agent }) => profile::default(&app, profile.as_deref(), agent),
        Some(Verb::Init(args)) => init::guided(&app, args),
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
        }) => match scan::configure(&app, key.as_deref(), value.as_deref())? {
            true => Ok(()),
            false => config::run(&app, app.target(profile.as_deref())?, key, value),
        },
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
        Some(Verb::Approval { setting, profile }) => {
            approval::run(&app, setting.as_deref(), profile.as_deref())
        }
        Some(Verb::Skin { skin }) => skin::run(&app, skin.as_deref()),
        Some(Verb::Upgrade) => upgrade::run(&app),
        Some(Verb::Versions) => show::versions(&app),
        Some(Verb::Install { program }) => install::run(&app, &program),
        Some(Verb::Uninstall { installed, yes }) => uninstall::run(&app, &installed, yes),
        Some(Verb::LsRemote { program }) => remote::run(&app, program.as_deref()),
        Some(Verb::Doctor { profile }) => doctor::run(&app, profile.as_deref()),
        Some(Verb::Scan {
            agent,
            guard: true,
            args,
            ..
        }) => {
            let agent = agent.unwrap_or(AgentKind::Claude);
            let profile = scan::guard_unmanaged(&app, agent, &args)?;
            let start = exposure::Start {
                agent,
                profile: &profile,
                cwd: &app.cwd,
                only: None,
            };
            before::tell(&app, &start, &args);
            Ok(())
        }
        Some(Verb::Scan { trusted: true, .. }) => scan::list_trusted(&app),
        Some(Verb::Scan {
            agent,
            profile,
            judge_preview: Some(file),
            ..
        }) => scan::judge_preview(&app, agent, profile.as_deref(), &file),
        Some(Verb::Scan {
            agent,
            profile,
            trust,
            judge,
            ..
        }) => scan::run(&app, agent, profile.as_deref(), &trust, judge),
        Some(Verb::Watch { json: true, .. }) => watch::print_json(&app),
        Some(Verb::Watch { what, run, dry, .. }) => watch::run(&app, what, run, dry),
        Some(Verb::Asker { what }) => asker::run(&app, what),
        Some(Verb::Copy { verb }) => copy::run(&app, verb),
        Some(Verb::Room { verb }) => room::run(&app, verb),
        Some(Verb::Recall(args)) => recall::run(&app, args),
        Some(Verb::Handoff(args)) => recall::handoff(&app, &args),
        Some(Verb::Guard(args)) => guard::run(&app, &args),
        Some(Verb::Review(args)) => review::run(&app, &args),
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
