use std::collections::BTreeSet;
use std::ffi::OsString;
use std::io::IsTerminal;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result, bail};
use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{self, Event, KeyEventKind};

use super::app::App;
use super::codeglance_weeks::Weeks;
use super::deadlines::Deadlines;
use super::limits;
use super::local_zone::LocalZone;
use super::recent_talks;
use super::rooms_watch;
use super::surroundings::Surroundings;
use super::{
    InitArgs, autorun, codeglance, codeglance_newer, config, doctor, gh_config, group, ide, init,
    login, outside, profile, quarantine, remove, room, room_review, run as launch, show, skin,
    update, upgrade,
};
use crate::core::agent::AgentKind;
use crate::core::codeglance as core_codeglance;
use crate::core::codeglance::version as codeglance_version;
use crate::core::config::{Key, NestConfig};
use crate::core::installed::Installed;
use crate::core::nest::Nest;
use crate::core::profile::{NAME_VAR, Profile, Profiles};
use crate::core::release::Version;
use crate::core::talks::Talk;
use crate::core::text::printable;
use crate::core::watch::reveal;
use crate::ui::dashboard::{Action, Dashboard, Depth, Glance, Here, Look, SKINS, Seen};
use crate::ui::{palette, screen, wizard};

const TICK: Duration = Duration::from_millis(250);
/// How old the rooms, the installed envai and the shown ages may be.
const LOOK: Duration = Duration::from_secs(3);

pub fn run(app: &App) -> Result<()> {
    if !std::io::stdin().is_terminal() {
        bail!("the dashboard needs a terminal. See envai --help for the commands")
    }
    let (profiles, here) = look(app)?;
    let mut board = Dashboard::new(profiles.list, here, app.home());
    palette::current();
    let (worn, trouble) = skin::worn(app);
    board.wear(Look::new(SKINS, worn, Depth::here()));
    board.message = trouble.map(Err);
    board.seen.this_session = app.this_session();
    board.seen.newer = upgrade::known(app);
    board.seen.codeglance_newest = codeglance_newer::known(app);
    let weeks = Weeks::start();
    look_around(app, &mut board.seen, &board.rows.profiles, &weeks);
    board.rows.offered = AgentKind::ALL.to_vec();
    let newer = upgrade::watch(app);
    let codeglance_newer = codeglance_newer::watch(app);
    let mut installed = upgrade::this_one();
    let mut deadlines = Deadlines::start();
    let mut limit_watch = limits::Watch::start();
    let mut recent_watch = recent_talks::Watch::start();
    let mut terminal = ratatui::init();
    let watch = Watch {
        newer: &newer,
        codeglance_newer: &codeglance_newer,
        weeks: &weeks,
        installed: installed.as_mut(),
        deadlines: &mut deadlines,
        limits: &mut limit_watch,
        recent: &mut recent_watch,
        rooms: rooms_watch::Watch::start(room::rooms_of(&app.paths)),
        zone: LocalZone::start(),
    };
    let result = session(app, &mut terminal, &mut board, watch);
    ratatui::restore();
    result
}

fn look(app: &App) -> Result<(Profiles, Here)> {
    let profiles = app.profiles_with_accounts()?;
    let starts = show::every_start(app, &profiles)?;
    let here = Here {
        dir: app.cwd.clone(),
        starts,
    };
    Ok((profiles, here))
}

/// What changes under the dashboard while it is open.
struct Watch<'a> {
    newer: &'a Receiver<Version>,
    codeglance_newer: &'a Receiver<Version>,
    weeks: &'a Weeks,
    installed: Option<&'a mut Installed>,
    deadlines: &'a mut Deadlines,
    limits: &'a mut limits::Watch,
    recent: &'a mut recent_talks::Watch,
    rooms: rooms_watch::Watch,
    zone: LocalZone,
}

impl Watch<'_> {
    /// What is due to be asked again beside the screen, asked.
    /// What is on the screen now, `seen`, may make some of it due earlier: a
    /// window that has reset, a session that is not named yet.
    fn ask_due(&mut self, app: &App, profiles: &[Profile], seen: &Seen) {
        if self.deadlines.is_due() {
            self.deadlines.ask(app, profiles);
        }
        if self.limits.is_due(
            seen.usage.values(),
            crate::core::utc::unix_seconds(SystemTime::now()),
        ) {
            self.limits.ask(app, profiles);
        }
        if self.recent.is_due(&seen.live) {
            self.recent.ask(profiles, &seen.live);
        }
        self.zone.ask_due();
    }

    /// What was found out beside the screen since the last look; whether
    /// anything was, so the screen changed.
    fn hand_in(&mut self, seen: &mut Seen) -> bool {
        let mut heard = false;
        if let Ok(version) = self.newer.try_recv() {
            seen.newer = Some(version);
            heard = true;
        }
        if let Ok(version) = self.codeglance_newer.try_recv() {
            seen.codeglance_newest = Some(version);
            heard = true;
        }
        for (home, ends) in self.deadlines.done() {
            seen.learn(home, ends);
            heard = true;
        }
        for (home, week) in self.weeks.done() {
            seen.count(home, week);
            heard = true;
        }
        for (home, found) in self.limits.done() {
            seen.measure(home.clone(), found.claude_windows());
            seen.usage.insert(home, found);
            heard = true;
        }
        for (home, talks) in self.recent.done() {
            seen.remember(home, talks);
            heard = true;
        }
        if let Some(offset) = self.zone.done() {
            seen.utc_offset = Some(offset);
            heard = true;
        }
        match self.rooms.done() {
            Some(Ok(snapshot)) => heard |= seen.rooms.receive(snapshot),
            Some(Err(error)) => heard |= seen.rooms.fail(printable(&format!("{error:#}"))),
            None => {}
        }
        heard
    }
}

fn session(
    app: &App,
    terminal: &mut DefaultTerminal,
    board: &mut Dashboard,
    mut watch: Watch,
) -> Result<()> {
    let mut around = Surroundings::start(&app.paths);
    let mut looked: Option<Instant> = None;
    // Drawn only where what it shows may have changed: a key, a resize,
    // news from beside the screen, a fresh look, or an answer to read.
    let mut changed = true;
    loop {
        watch.ask_due(app, &board.rows.profiles, &board.seen);
        let (open, mark) = board.seen.rooms.request();
        watch.rooms.ask_due(open, mark, LOOK);
        changed |= watch.hand_in(&mut board.seen);
        around.ask_due(board, || codeglance::program(app));
        changed |= around.hand_in(board);
        let stale = looked.is_none_or(|at| at.elapsed() >= LOOK);
        changed |= stale;
        if stale {
            board.seen.now = SystemTime::now();
            let installed = watch.installed.as_mut();
            board.seen.installed = installed.and_then(|it| it.look().cloned());
            looked = Some(Instant::now());
        }
        if changed {
            terminal.draw(|frame| board.draw(frame))?;
        }
        // Read after the question is drawn: a first run may take a while.
        changed = false;
        if let Some(open) = board.mode.quarantine() {
            changed = open.due().is_some();
            quarantine::read_due(app, open);
        }
        let (heard, action) = next_action(board)?;
        changed |= heard;
        let Some(action) = action else {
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
        let (profiles, here) = look(app)?;
        if takes_terminal(&action) {
            watch.deadlines.ask(app, &profiles.list);
        }
        board.rows.reload(profiles.list, here);
        look_around(app, &mut board.seen, &board.rows.profiles, watch.weeks);
        around.forget();
        watch.rooms.forget();
        looked = None;
        board.answer(&action, outcome.map_err(|error| format!("{error:#}")));
    }
}

/// Whether anything was heard within a tick (a key, a resize), and the
/// action a key asked for.
fn next_action(board: &mut Dashboard) -> Result<(bool, Option<Action>)> {
    if !event::poll(TICK)? {
        return Ok((false, None));
    }
    let Event::Key(key) = event::read()? else {
        return Ok((true, None));
    };
    if key.kind != KeyEventKind::Press {
        return Ok((true, None));
    }
    Ok((true, board.hear(key)))
}

/// Anything that may print, ask or install.
fn takes_terminal(action: &Action) -> bool {
    !matches!(
        action,
        Action::Quit
            | Action::Unuse
            | Action::Rename(..)
            | Action::Set(..)
            | Action::Give(..)
            | Action::Group(..)
            | Action::Ungroup(..)
            | Action::Ide
            | Action::Codeglance(..)
            | Action::Restore(..)
            | Action::Forget(..)
            | Action::Reveal(..)
            | Action::Watch(..)
            | Action::Wear(..)
            | Action::Room(..)
    )
}

/// What only an action changes: looked at when the dashboard opens and
/// after each action, never on the clock. The weeks are counted beside it.
fn look_around(app: &App, seen: &mut Seen, profiles: &[Profile], weeks: &Weeks) {
    seen.ides = ide::lacking(app);
    seen.codeglance = glance(app, profiles);
    weeks.ask(app, profiles, &seen.codeglance);
    seen.missing = missing(app.home());
}

/// The agents whose own command is neither on the `PATH` nor where their
/// installer puts it.
fn missing(home: &Path) -> BTreeSet<AgentKind> {
    let path = std::env::var_os("PATH");
    let lacking = AgentKind::ALL.into_iter();
    lacking
        .filter(|kind| !kind.is_installed(path.clone(), home))
        .collect()
}

/// Asked again after each action only: a profile's settings can be large.
fn glance(app: &App, profiles: &[Profile]) -> Glance {
    let on: Vec<&Profile> = profiles
        .iter()
        .filter(|profile| codeglance::is_on(profile, app.home()))
        .collect();
    let waiting = on
        .iter()
        .filter(|profile| codeglance::waits(profile))
        .map(|profile| profile.home.clone())
        .collect();
    let program = codeglance::program(app);
    let install = core_codeglance::getting(std::env::var_os("PATH"));
    Glance {
        installed: program.is_some(),
        upgrade: core_codeglance::upgrading(program.as_deref(), std::env::var_os("PATH")),
        version: program.and_then(|program| codeglance_version(&program)),
        on: on.iter().map(|profile| profile.home.clone()).collect(),
        waiting,
        install,
    }
}

/// Gives the terminal to another program and takes it back.
fn outside(
    terminal: &mut DefaultTerminal,
    work: impl FnOnce() -> Result<String>,
) -> Result<Result<String>> {
    terminal.clear()?;
    ratatui::restore();
    screen::blank(&mut std::io::stdout())?;
    let outcome = work();
    *terminal = ratatui::init();
    terminal.clear()?;
    Ok(outcome)
}

const NEXT_START: &str = "From the next start of Claude";
const KEPT_FOR_CONFINE: &str = "Kept. It counts once confine is on";

fn counts_from(config: &NestConfig) -> String {
    let counts = match (config.confine, config.sandbox_commands) {
        (true, _) => NEXT_START,
        (false, true) => {
            "From the next start, for the commands of Claude; for the rest turn confine on"
        }
        (false, false) => KEPT_FOR_CONFINE,
    };
    counts.into()
}

/// The option kept as `envai config` keeps it, and from when it counts.
fn set_option(app: &App, nest: &Nest, key: Key, value: &str) -> Result<String> {
    let after = match config::set(app, nest, key, value) {
        Err(_) if key == Key::Env && !can_be_env(value, app.home()) => bail!(NOT_ENV),
        outcome => outcome?,
    };
    let mut kept = kept(key, &after);
    if key == Key::GhConfig {
        for line in gh_config::left_to_do(app, nest, after.gh_config.as_deref())? {
            kept = format!("{kept}\n{line}");
        }
        kept = gh_config::with_wrapper_news(app, kept);
    }
    Ok(kept)
}

fn kept(key: Key, after: &NestConfig) -> String {
    match key {
        Key::AllowNet => counts_from(after),
        Key::AllowRecall if after.allow_recall && !after.confine => KEPT_FOR_CONFINE.into(),
        _ => NEXT_START.into(),
    }
}

/// The refusal of a variable repeats what was typed, which may be a token:
/// on this screen it is told without it.
const NOT_ENV: &str = "Not kept. Each is NAME=value with a comma between, a name is letters, \
     digits and _, and those that place a profile are envai's";

fn can_be_env(value: &str, home: &Path) -> bool {
    NestConfig::default().set(Key::Env, value, home).is_ok()
}

fn carry_out(app: &App, action: &Action) -> Result<String> {
    match action {
        Action::Quit => Ok(String::new()),
        Action::Open(home) => open(app, home),
        Action::Resume(home, talk) => resume(app, home, talk),
        Action::Use(home) => {
            let said = profile::set(app, &name(app, home)?, &app.cwd)?;
            app.make_typing_work();
            Ok(said)
        }
        Action::Unuse => profile::unset(app, &app.cwd),
        Action::SignIn(home) => {
            match plain(app, home)? {
                Some(profile) => outside::login(app, &profile)?,
                None => login::sign_in(app, &nest(app, home)?)?,
            }
            Ok("Signed in".into())
        }
        Action::SignOut(home) => {
            match plain(app, home)? {
                Some(profile) => outside::logout(app, &profile)?,
                None => login::sign_out(app, &nest(app, home)?)?,
            }
            Ok("Signed out".into())
        }
        Action::Rename(home, new) => profile::rename(app, &name(app, home)?, new),
        Action::Default(home) => {
            let said = profile::make_default(app, &name(app, home)?)?;
            app.make_typing_work();
            Ok(said)
        }
        Action::Update(home) => update::quietly(app, &nest(app, home)?),
        Action::Set(home, key, value) => set_option(app, &nest(app, home)?, *key, value),
        Action::Give(home, folders) => {
            let after = config::give(app, &nest(app, home)?, folders.clone())?;
            Ok(counts_from(&after))
        }
        Action::Group(home, name, folders) => {
            group::set(app, &nest(app, home)?, name, folders.clone())
        }
        Action::Ungroup(home, name) => group::remove(app, &nest(app, home)?, name),
        Action::Ide => ide::set_up_those(app),
        Action::Upgrade => upgrade::become_newer(app),
        Action::Restart => upgrade::restart(),
        Action::Doctor(home) => {
            let outcome = doctor::whole(app, &nest(app, home)?);
            wait_for_enter()?;
            outcome.map(|()| "All is well".into())
        }
        Action::Remove(home) => {
            let nest = match plain(app, home)? {
                Some(_) => Nest::on_profile(&app.cwd, home, &app.paths),
                None => nest(app, home)?,
            };
            remove::remove(app, &nest)
        }
        Action::Add(new) => {
            let nest = profile::create(app, new, None)?;
            update::install(app, &nest, |message| println!("{message}"))?;
            login::sign_in(app, &nest)?;
            Ok(format!("{new} is ready. Press u to use it in this folder"))
        }
        Action::Own => {
            if init::private(app, InitArgs::default(), true)? {
                Ok("This folder has a login of its own".into())
            } else {
                Ok("Nothing changed".into())
            }
        }
        Action::Codeglance(home, on) => codeglance::switch(app, home, *on),
        Action::FirstStart(kind) => {
            outside::first(app, *kind, &app.cwd)?;
            back(app, kind.agent().title(), &app.cwd)
        }
        Action::InstallAgent(kind) => {
            let agent = kind.agent();
            seen_through(agent.getting().run(std::env::var_os("PATH"), app.home()))?;
            Ok(format!(
                "{} is installed. Enter on its row of the main screen starts it",
                agent.title()
            ))
        }
        Action::InstallCodeglance(asked) => {
            let installed = seen_through(codeglance::install(app))?;
            match asked {
                Some(home) => codeglance::switch(app, home, true),
                None => Ok(installed),
            }
        }
        Action::UpgradeCodeglance => seen_through(codeglance::upgrade(app)),
        Action::Restore(id) => quarantine::restore(&app.paths.config_dir, app.home(), id),
        Action::Forget(id) => quarantine::forget(&app.paths.config_dir, app.home(), id),
        Action::Reveal(id) => quarantine::reveal(&app.paths.config_dir, id, reveal::show),
        Action::Watch(on) => quarantine::switch(app, *on),
        Action::Room(asked) => room_review::answer(&room::rooms_of(&app.paths), asked),
        Action::Wear(skin) => skin::keep(app, skin)
            .with_context(|| format!("{} is worn until envai closes", skin.name)),
    }
}

/// An installer's failure stays on the screen until the person has read it.
fn seen_through<T>(outcome: Result<T>) -> Result<T> {
    if outcome.is_err() {
        wait_for_enter()?;
    }
    outcome
}

fn name(app: &App, home: &Path) -> Result<String> {
    let profiles = app.profiles()?;
    let profile = profiles.at(home).context("that profile is gone")?;
    Ok(profile.name.clone())
}

fn nest(app: &App, home: &Path) -> Result<Nest> {
    app.target(Some(&name(app, home)?))
}

/// The profile, where it is of an agent envai only starts.
fn plain(app: &App, home: &Path) -> Result<Option<Profile>> {
    app.unmanaged(Some(&name(app, home)?))
}

/// The selected Claude in the folder the person is in, or in one of its own
/// when that is the home folder.
fn open(app: &App, home: &Path) -> Result<String> {
    let profiles = app.profiles()?;
    let profile = profiles.at(home).context("that profile is gone")?;
    let choices = profile.choices(&app.cwd, app.home());
    let Some(folder) = wizard::place(&choices, app.home())? else {
        return Ok("Nothing was started".into());
    };
    start(app, profile, &folder, &[])
}

/// A conversation goes on where it was.
fn resume(app: &App, home: &Path, talk: &Talk) -> Result<String> {
    let profiles = app.profiles()?;
    let profile = profiles.at(home).context("that profile is gone")?;
    let args = resume_args(profile.agent, &talk.id)?;
    start(app, profile, &talk.folder, &args)
}

fn resume_args(agent: AgentKind, id: &str) -> Result<[&str; 2]> {
    if !crate::core::talks::is_an_id(id) {
        bail!("invalid session id")
    }
    let command = match agent {
        AgentKind::Codex => "resume",
        AgentKind::Claude => "--resume",
        AgentKind::Antigravity => bail!("this agent has no history"),
    };
    Ok([command, id])
}

fn start(app: &App, profile: &Profile, folder: &Path, args: &[&str]) -> Result<String> {
    let args: Vec<_> = args.iter().map(OsString::from).collect();
    let real = folder.canonicalize();
    let folder = real.as_deref().unwrap_or(folder);
    if !profile.agent.agent().is_managed() {
        outside::open(app, profile, folder, &args)?;
        return back(app, &profile.name, folder);
    }
    match app.nest_in(profile, folder) {
        Some(nest) => {
            let inside = folder.starts_with(nest.root());
            let cwd = if inside { folder } else { nest.root() };
            launch::session(app, &nest, cwd, &args)?;
            return back(app, &profile.name, cwd);
        }
        None => {
            launch::before_usual(app, folder, &[])?;
            let mut claude = launch::usual(folder);
            claude.env(NAME_VAR, &profile.name);
            claude.args(args).status().context("cannot start Claude")?;
        }
    }
    back(app, &profile.name, folder)
}

/// Back from a session in `cwd`: what the agent left there that runs by
/// itself is told before the dashboard takes the screen again.
fn back(app: &App, name: &str, cwd: &Path) -> Result<String> {
    if autorun::tell(app, cwd) {
        wait_for_enter()?;
    }
    Ok(format!("Back from {name}"))
}

fn wait_for_enter() -> Result<()> {
    println!("\nPress Enter to go back");
    std::io::stdin()
        .read_line(&mut String::new())
        .context("cannot read the key")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc::channel;

    use super::*;
    use crate::ui::dashboard::RoomAsk;

    #[test]
    fn codex_resume_accepts_only_plain_ids() {
        for id in ["", "-x", "a b", "a/b", "é"] {
            assert!(resume_args(AgentKind::Codex, id).is_err());
        }
        assert_eq!(
            resume_args(AgentKind::Claude, "a-9").unwrap(),
            ["--resume", "a-9"]
        );
        assert_eq!(
            resume_args(AgentKind::Codex, "a-9").unwrap(),
            ["resume", "a-9"]
        );
        assert!(resume_args(AgentKind::Antigravity, "a-9").is_err());
    }

    /// What works beside the screen, with nothing found out yet.
    struct Beside {
        newer: Receiver<Version>,
        codeglance_newer: Receiver<Version>,
        weeks: Weeks,
        deadlines: Deadlines,
        limits: limits::Watch,
        recent: recent_talks::Watch,
    }

    impl Beside {
        fn new(newer: Receiver<Version>) -> Self {
            Self {
                newer,
                codeglance_newer: channel().1,
                weeks: Weeks::start(),
                deadlines: Deadlines::start(),
                limits: limits::Watch::start(),
                recent: recent_talks::Watch::start(),
            }
        }

        fn watch(&mut self, zone: LocalZone) -> Watch<'_> {
            let rooms = crate::core::room::store::Rooms::at(PathBuf::new());
            Watch {
                newer: &self.newer,
                codeglance_newer: &self.codeglance_newer,
                weeks: &self.weeks,
                installed: None,
                deadlines: &mut self.deadlines,
                limits: &mut self.limits,
                recent: &mut self.recent,
                rooms: rooms_watch::Watch::start(rooms),
                zone,
            }
        }
    }

    fn nothing_seen() -> Seen {
        let here = Here {
            dir: PathBuf::new(),
            starts: Vec::new(),
        };
        Dashboard::new(Vec::new(), here, Path::new("/nowhere")).seen
    }

    #[test]
    fn only_news_from_beside_the_screen_says_it_changed() {
        let (tell_newer, newer) = channel();
        let mut beside = Beside::new(newer);
        let mut watch = beside.watch(LocalZone::start());
        let mut seen = nothing_seen();
        assert!(!watch.hand_in(&mut seen), "nothing new");
        let version: Version = "9.9.9".parse().unwrap();
        tell_newer.send(version.clone()).unwrap();
        assert!(watch.hand_in(&mut seen), "a newer envai");
        assert_eq!(seen.newer, Some(version));
        assert!(!watch.hand_in(&mut seen), "told once");
    }

    #[test]
    fn the_offset_of_the_clock_is_handed_to_the_screen_once() {
        let mut beside = Beside::new(channel().1);
        let mut watch = beside.watch(LocalZone::asking(|| Some(19_800)));
        let mut seen = nothing_seen();
        watch.zone.ask_due();
        let until = Instant::now() + Duration::from_secs(20);
        while !watch.hand_in(&mut seen) {
            assert!(Instant::now() < until, "it was never handed in");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(seen.utc_offset, Some(19_800));
        assert!(!watch.hand_in(&mut seen), "told once");
        assert_eq!(seen.utc_offset, Some(19_800), "and kept");
    }

    #[test]
    fn what_limits_commands_says_from_when_it_counts() {
        let of = |confine, sandbox_commands| {
            counts_from(&NestConfig {
                confine,
                sandbox_commands,
                ..NestConfig::default()
            })
        };
        assert_eq!(of(true, false), NEXT_START);
        assert_eq!(of(true, true), NEXT_START);
        assert!(of(false, true).contains("for the commands"));
        assert_eq!(of(false, false), KEPT_FOR_CONFINE);
    }

    #[test]
    fn an_option_says_from_when_it_counts() {
        let home = Path::new("/nowhere");
        let of = |key, value: &str, confine| {
            let mut after = NestConfig {
                confine,
                ..NestConfig::default()
            };
            after.set(key, value, home).unwrap();
            kept(key, &after)
        };
        assert_eq!(of(Key::Strict, "off", false), NEXT_START);
        assert_eq!(of(Key::AllowNet, "none", true), NEXT_START);
        assert_eq!(of(Key::AllowNet, "none", false), KEPT_FOR_CONFINE);
        assert_eq!(of(Key::AllowRecall, "on", true), NEXT_START);
        assert_eq!(of(Key::AllowRecall, "on", false), KEPT_FOR_CONFINE);
        assert_eq!(of(Key::AllowRecall, "off", false), NEXT_START);
    }

    #[test]
    fn what_is_asked_of_a_room_is_answered_without_leaving_the_screen() {
        let asked = RoomAsk::Decision("r".into());
        assert!(!takes_terminal(&Action::Room(asked)));
    }
}
