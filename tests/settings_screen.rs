//! The settings of the dashboard: every row, what opens to change it, what
//! is asked first, where the person is afterwards, and what is never shown.

#[path = "support/settings.rs"]
mod settings;

use std::path::{Path, PathBuf};

use envai::core::agent::AgentKind;
use envai::core::config::{Key, NestConfig};
use envai::core::folders::Folders;
use envai::core::identity::{Identity, Login};
use envai::core::profile::{Kind, Profile};
use envai::core::registry::Record;
use envai::ui::dashboard::{
    Action, Dashboard, Field, Here, Item, Mode, Offer, Question, SKINS, Settings, Watching,
};
use envai::ui::listing::{Reason, Starts};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode::{self, *};
use settings::{change, goes_to, row, shown};

const HOME: &str = "/Users/x";
const PAGE: Mode = Mode::Browse;
/// What a page of settings may hold and a screen may not.
const TOKEN: &str = "tok-5f1c";

fn home() -> PathBuf {
    Path::new(HOME).join(".claude-work")
}

fn profile(agent: AgentKind, kind: Kind, config: Option<NestConfig>) -> Profile {
    Profile {
        agent,
        name: "work".into(),
        kind,
        home: home(),
        identity: Identity {
            login: Login::Held,
            email: None,
            plan: None,
            company: None,
        },
        record: config.map(|config| Record {
            agent,
            config,
            installed: None,
        }),
        folders: Default::default(),
        is_default: false,
    }
}

fn board_of(profiles: Vec<Profile>) -> Dashboard {
    console::set_colors_enabled(false);
    let here = Here {
        dir: Path::new(HOME).join("app"),
        starts: vec![Starts {
            profile: home(),
            reason: Reason::Default,
        }],
    };
    Dashboard::new(profiles, here, Path::new(HOME))
}

/// A Claude that envai keeps, set up so.
fn with(config: NestConfig) -> Dashboard {
    board_of(vec![profile(AgentKind::Claude, Kind::Made, Some(config))])
}

fn plain() -> Dashboard {
    with(NestConfig::default())
}

/// The options as `envai config` would leave them.
fn having(options: &[(Key, &str)]) -> NestConfig {
    let mut config = NestConfig::default();
    for (key, value) in options {
        config.set(*key, value, Path::new(HOME)).unwrap();
    }
    config
}

fn set(key: Key, value: &str) -> Action {
    Action::Set(home(), key, value.into())
}

fn type_in(board: &mut Dashboard, text: &str) {
    for sign in text.chars() {
        assert_eq!(board.press(Char(sign)), None);
    }
}

fn wipe(board: &mut Dashboard) {
    for _ in 0..60 {
        board.press(Backspace);
    }
}

/// The names of the rows, from the first down.
fn names(board: &mut Dashboard) -> Vec<String> {
    board.mode = Mode::Browse;
    board.press(Char(','));
    let mut names: Vec<String> = Vec::new();
    for _ in 0..40 {
        let name = row(board).split("  ").next().unwrap().to_owned();
        if names.last() == Some(&name) {
            return names;
        }
        names.push(name);
        board.press(Down);
    }
    panic!("there is no last one: {names:?}")
}

/// On this row of the page, with nothing over it.
fn is_on(board: &Dashboard, name: &str) -> bool {
    matches!(board.mode, Mode::Settings(_))
        && board.mode.front() == &board.mode
        && row(board).starts_with(&format!("{name}  "))
}

fn screen(board: &Dashboard, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| board.draw(frame)).unwrap();
    let rows = terminal.backend().buffer().content.chunks(width.into());
    rows.map(|row| row.iter().map(|cell| cell.symbol()).collect::<String>() + "\n")
        .collect()
}

const OF_ENVAI: [&str; 2] = ["skin", "quarantine watch"];
const OPTIONS: [&str; 16] = [
    "base",
    "channel",
    "confine",
    "strict",
    "sandbox-commands",
    "allow-read",
    "allow-edit",
    "allow-net",
    "allow-mcp",
    "allow-recall",
    "judge",
    "inherit",
    "env",
    "env-keep",
    "args",
    "gh-config",
];

#[test]
fn a_comma_opens_them_and_esc_or_q_goes_back() {
    for leave in [Esc, Char('q')] {
        let mut board = plain();
        board.message = Some(Ok("said before".into()));
        assert_eq!(board.press(Char(',')), None);
        assert_eq!(board.mode, Mode::Settings(Settings::default()));
        assert_eq!(board.message, None);
        let page = shown(&board);
        for part in [" Settings ", "ENVAI ─", "WORK ─", "↑↓ move", "esc close"] {
            assert!(page.contains(part), "{part}\n{page}");
        }
        assert!(!page.contains("q quit"), "{page}");
        assert_eq!(board.press(leave), None);
        assert_eq!(board.mode, PAGE);
        assert!(shown(&board).contains(", settings"));
    }
}

#[test]
fn the_keys_move_and_stop_at_the_ends() {
    let mut board = plain();
    board.press(Char(','));
    for (key, name) in [
        (Up, "skin"),
        (Char('k'), "skin"),
        (Down, "quarantine watch"),
        (Char('j'), "use everywhere else"),
        (Up, "quarantine watch"),
        (Down, "use everywhere else"),
        (Char('k'), "quarantine watch"),
        (Char('z'), "quarantine watch"),
        (Left, "quarantine watch"),
    ] {
        assert_eq!(board.press(key), None);
        assert!(is_on(&board, name), "{key:?} {name}");
    }
    for _ in 0..40 {
        board.press(Down);
    }
    assert!(is_on(&board, "folder groups"));
    board.press(Up);
    assert!(is_on(&board, "gh-config"), "the end is not run past");
}

#[test]
fn a_key_on_the_page_takes_the_message_away() {
    let mut board = plain();
    board.press(Char(','));
    board.message = Some(Ok("done".into()));
    board.press(Down);
    assert_eq!(board.message, None);
}

/// Each agent and each kind of profile has the rows that do something for it.
#[test]
fn each_profile_has_the_rows_that_apply_to_it() {
    let of = |agent, kind| names(&mut board_of(vec![profile(agent, kind, None)]));
    let shared = ["use everywhere else", "codeglance"];
    let claude = [&OF_ENVAI[..], &shared, &OPTIONS, &["folder groups"]].concat();
    for kind in [Kind::Made, Kind::Found] {
        assert_eq!(of(AgentKind::Claude, kind), claude, "{kind:?}");
    }
    let own = [&OF_ENVAI[..], &["codeglance"], &OPTIONS, &["folder groups"]].concat();
    assert_eq!(of(AgentKind::Claude, Kind::Own), own, "one folder has it");
    let few = [&OF_ENVAI[..], &shared].concat();
    assert_eq!(of(AgentKind::Claude, Kind::Usual), few);
    for agent in [AgentKind::Codex, AgentKind::Antigravity] {
        for kind in [Kind::Made, Kind::Usual] {
            assert_eq!(of(agent, kind), few, "{agent:?} {kind:?}");
        }
    }
}

#[test]
fn every_option_of_the_command_line_has_its_row() {
    assert_eq!(Key::ALL.map(Key::name), OPTIONS);
    let mut board = plain();
    for key in Key::ALL {
        assert!(goes_to(&mut board, key.name()));
        assert!(row(&board).contains(key.help()), "{}", row(&board));
        board.mode = Mode::Browse;
    }
}

#[test]
fn an_agent_with_no_profile_has_only_what_is_envais() {
    let mut board = plain();
    board.rows.offered = vec![AgentKind::Codex];
    board.press(Down);
    assert_eq!(names(&mut board), OF_ENVAI);
    assert!(!shown(&board).contains("WORK ─"), "no heading over nothing");
    let mut empty = board_of(Vec::new());
    assert_eq!(names(&mut empty), OF_ENVAI);
}

/// What left the main screen does nothing there, for any profile.
#[test]
fn a_letter_that_moved_here_does_nothing_on_the_main_screen() {
    for (agent, kind) in [
        (AgentKind::Claude, Kind::Made),
        (AgentKind::Claude, Kind::Usual),
        (AgentKind::Claude, Kind::Own),
        (AgentKind::Codex, Kind::Made),
    ] {
        for key in "bcfgwmsa".chars() {
            let mut board = board_of(vec![profile(agent, kind, None)]);
            board.seen.ides = vec!["VS Code".into()];
            assert_eq!(board.press(Char(key)), None, "{key}");
            assert_eq!(board.mode, Mode::Browse, "{key}");
            assert_eq!(board.message, None, "{key}");
        }
        // The key that set up the editors has the details now, and only shows.
        let mut board = board_of(vec![profile(agent, kind, None)]);
        board.seen.ides = vec!["VS Code".into()];
        assert_eq!(board.press(Char('i')), None);
        assert!(matches!(board.mode, Mode::Details(_)));
        assert_eq!(board.message, None);
    }
    let footer = shown(&plain());
    for gone in [
        "b base",
        "c confine",
        "f folders",
        "g groups",
        "w sites",
        "m mcp",
        "s use everywhere",
        "a codeglance",
        "i set up",
    ] {
        assert!(!footer.contains(gone), "{gone}\n{footer}");
    }
}

#[test]
fn a_switch_is_turned_with_enter_and_the_person_stays_on_it() {
    for key in [
        Key::Confine,
        Key::Strict,
        Key::SandboxCommands,
        Key::AllowRecall,
        Key::Inherit,
    ] {
        let mut board = plain();
        let is_on_first = NestConfig::default().get(key, Path::new(HOME)) == "on";
        let other = if is_on_first { "off" } else { "on" };
        let mut action = change(&mut board, key.name());
        if let Mode::Confirm(_) = board.mode.front() {
            action = board.press(Char('y'));
        }
        assert_eq!(action, Some(set(key, other)), "{}", key.name());
        assert!(is_on(&board, key.name()));
        for outcome in [Ok("From the next start".to_owned()), Err("no".to_owned())] {
            board.answer(&set(key, other), outcome.clone());
            assert!(is_on(&board, key.name()), "nothing was typed to keep");
            assert_eq!(board.message, Some(outcome));
        }
        // Strict goes on to whole before it is off again.
        if key == Key::Strict {
            continue;
        }
        // Once kept it is turned the other way.
        let mut board = with(having(&[(key, other)]));
        assert!(goes_to(&mut board, key.name()));
        assert!(row(&board).contains(&format!(" {other} ")));
        let mut action = board.press(Enter);
        if let Mode::Confirm(_) = board.mode.front() {
            action = board.press(Char('y'));
        }
        let first = if is_on_first { "on" } else { "off" };
        assert_eq!(action, Some(set(key, first)), "{}", key.name());
    }
}

#[test]
fn strict_goes_through_its_three_steps() {
    for (now, next) in [("off", "on"), ("on", "whole")] {
        let mut board = with(having(&[(Key::Strict, now)]));
        let action = change(&mut board, "strict");
        assert_eq!(
            action,
            Some(set(Key::Strict, next)),
            "{now}: nothing is asked"
        );
    }
}

/// Each with what the line holds as it opens and what is typed in its place.
#[test]
fn a_text_opens_with_what_it_is_now_and_is_kept_with_enter() {
    let empty: &[(Key, &str)] = &[];
    for (key, before, opens_with, typed) in [
        (Key::Base, empty, "", "/base"),
        (Key::Base, &[(Key::Base, "none")], "", "/base"),
        (Key::Channel, empty, "usual", "stable"),
        (Key::Channel, &[(Key::Channel, "latest")], "latest", "usual"),
        (Key::AllowNet, empty, "any", "none"),
        (Key::AllowNet, &[(Key::AllowNet, "none")], "none", "a.org"),
        (
            Key::AllowNet,
            &[(Key::AllowNet, "a.org,b.org")],
            "a.org,b.org",
            "a.org",
        ),
        (Key::AllowMcp, empty, "any", "none"),
        (Key::AllowMcp, &[(Key::AllowMcp, "none")], "none", "docs"),
        (Key::EnvKeep, empty, "", "CLAUDE_CODE_USE_BEDROCK"),
        (
            Key::EnvKeep,
            &[(Key::EnvKeep, "ANTHROPIC_MODEL")],
            "ANTHROPIC_MODEL",
            "",
        ),
        (Key::GhConfig, empty, "", "/gh"),
    ] {
        let mut board = with(having(before));
        let name = key.name();
        assert_eq!(change(&mut board, name), None);
        let line = |text: &str| Mode::Type(Field::Option(key), text.into());
        assert_eq!(board.mode.front(), &line(opens_with), "{name}");
        let dialog = shown(&board);
        assert!(dialog.contains(&format!(" {name} of work ")), "{dialog}");
        assert!(dialog.contains("esc cancel"), "{dialog}");
        wipe(&mut board);
        type_in(&mut board, typed);
        let kept = set(key, typed);
        assert_eq!(board.press(Enter), Some(kept.clone()), "{name}");
        assert!(is_on(&board, name));
        board.answer(&kept, Ok("From the next start".into()));
        assert!(is_on(&board, name));
        board.press(Enter);
        board.answer(&kept, Err("that will not do".into()));
        assert_eq!(board.mode.front(), &line(typed), "typed text is kept");
        assert!(shown(&board).contains("that will not do"));
        assert_eq!(board.press(Esc), None);
        assert!(is_on(&board, name));
        assert_eq!(board.message, None);
    }
}

/// What will not do is not judged here: it goes to `envai config`, which
/// says why.
#[test]
fn a_value_that_will_not_do_is_left_for_config_to_refuse() {
    for (key, wrong) in [(Key::Channel, "newest"), (Key::AllowNet, "a b")] {
        let mut board = plain();
        change(&mut board, key.name());
        wipe(&mut board);
        type_in(&mut board, wrong);
        assert_eq!(board.press(Enter), Some(set(key, wrong)));
    }
}

#[test]
fn either_list_of_folders_opens_both() {
    let folders = Folders {
        read: vec!["/docs".into()],
        edit: vec!["/work".into()],
    };
    for name in ["allow-read", "allow-edit"] {
        let config = NestConfig {
            allow_read: folders.read.clone(),
            allow_edit: folders.edit.clone(),
            ..NestConfig::default()
        };
        let mut board = with(config);
        assert_eq!(change(&mut board, name), None);
        assert!(matches!(board.mode.front(), Mode::Pick(_)));
        assert_eq!(board.press(Esc), None);
        assert!(is_on(&board, name));
        board.press(Enter);
        let give = Action::Give(home(), folders.clone());
        assert_eq!(board.press(Enter), Some(give.clone()));
        assert!(is_on(&board, name));
        board.answer(&give, Err("it could let itself out".into()));
        assert!(is_on(&board, name));
        assert!(shown(&board).contains("it could let itself out"));
    }
}

#[test]
fn the_groups_open_from_their_row() {
    let mut board = plain();
    assert!(goes_to(&mut board, "folder groups"));
    assert!(row(&board).contains("none"));
    board.press(Enter);
    assert_eq!(
        board.mode.front(),
        &Mode::Type(Field::NewGroup, String::new())
    );
    board.press(Esc);
    assert!(is_on(&board, "folder groups"));

    let group = |edit: &str| Folders {
        read: vec![],
        edit: vec![edit.into()],
    };
    let groups = [("back".into(), group("/b")), ("site".into(), group("/s"))];
    let mut board = with(NestConfig {
        groups: groups.into(),
        ..NestConfig::default()
    });
    assert!(goes_to(&mut board, "folder groups"));
    assert!(row(&board).contains("back, site"));
    board.press(Enter);
    assert!(matches!(board.mode.front(), Mode::Groups(_)));
    // From the groups to the folders of one and back up, a step at a time.
    board.press(Enter);
    assert!(matches!(board.mode.front(), Mode::Pick(_)));
    board.press(Esc);
    assert!(matches!(board.mode.front(), Mode::Groups(_)));
    board.press(Esc);
    assert!(is_on(&board, "folder groups"));
}

#[test]
fn a_skin_is_chosen_from_its_row() {
    for (key, wears) in [(Enter, true), (Esc, false)] {
        let mut board = plain();
        assert!(goes_to(&mut board, "skin"));
        assert!(row(&board).contains(SKINS[0].name));
        assert_eq!(board.press(Enter), None);
        assert!(matches!(board.mode.front(), Mode::Skins(_)));
        assert!(!shown(&board).contains(" Settings "), "the board is seen");
        let worn = board.press(key);
        assert_eq!(worn, wears.then_some(Action::Wear(SKINS[0])));
        assert!(is_on(&board, "skin"));
        if let Some(action) = worn {
            board.answer(&action, Ok("worn".into()));
            assert!(is_on(&board, "skin"));
        }
    }
}

/// Turning it on or off, and what each asks, is in `quarantine_screen`.
#[test]
fn the_watch_says_how_it_is() {
    for (watch, said) in [
        (Watching::On, "on"),
        (Watching::Off, "off"),
        (Watching::Outside, "turned off outside envai"),
    ] {
        let mut board = plain();
        board.seen.quarantine.watch = watch;
        assert!(goes_to(&mut board, "quarantine watch"));
        assert!(row(&board).contains(&format!("  {said}  ")), "{said}");
    }
}

/// The question stands over the settings, not in a quarantine that is open
/// behind it.
#[test]
fn the_watch_is_asked_about_over_the_settings() {
    let mut board = plain();
    board.seen.quarantine.watch = Watching::On;
    board.seen.quarantine.items = Vec::<Item>::new();
    change(&mut board, "quarantine watch");
    let page = shown(&board);
    assert!(page.contains("Turn the watch off?"), "{page}");
    assert!(page.contains(" Settings "), "{page}");
    assert!(!page.contains("Nothing in quarantine"), "{page}");
}

#[test]
fn an_ide_has_a_row_until_it_is_set_up() {
    let mut board = plain();
    board.seen.ides = vec!["VS Code".into(), "Cursor".into()];
    assert_eq!(change(&mut board, "IDE setup"), Some(Action::Ide));
    assert!(row(&board).contains("not yet: VS Code, Cursor"));
    board.answer(&Action::Ide, Err("cannot write".into()));
    assert!(is_on(&board, "IDE setup"));
    board.seen.ides = Vec::new();
    board.answer(&Action::Ide, Ok("set up".into()));
    assert!(is_on(&board, "use everywhere else"), "the next one down");
    let mut bare = board_of(Vec::new());
    bare.seen.ides = vec!["VS Code".into()];
    change(&mut bare, "IDE setup");
    bare.seen.ides = Vec::new();
    assert!(is_on(&bare, "quarantine watch"), "it was the last one");
}

#[test]
fn a_profile_is_used_everywhere_else_from_its_row() {
    let mut board = plain();
    let action = change(&mut board, "use everywhere else");
    assert_eq!(action, Some(Action::Default(home())));
    assert!(row(&board).contains("  no  "));
    board.rows.profiles[0].is_default = true;
    board.answer(&action.unwrap(), Ok("used".into()));
    assert!(row(&board).contains("  yes  "));
    assert_eq!(board.press(Enter), None);
    assert!(is_on(&board, "use everywhere else"));
    let Some(Ok(said)) = &board.message else {
        panic!("{:?}", board.message)
    };
    assert!(said.contains("for another profile"), "{said}");
}

#[test]
fn codeglance_is_turned_offered_or_waits_for_the_agent() {
    let mut board = plain();
    board.seen.codeglance.installed = true;
    assert!(goes_to(&mut board, "codeglance"));
    assert!(row(&board).contains("  off  "), "{}", row(&board));
    let on = Action::Codeglance(home(), true);
    assert_eq!(board.press(Enter), Some(on.clone()));
    assert!(is_on(&board, "codeglance"));
    board.answer(&on, Err("the agent said no".into()));
    assert!(is_on(&board, "codeglance"));
    board.seen.codeglance.on = [home()].into();
    assert!(row(&board).contains("  on  "), "{}", row(&board));
    let off = Action::Codeglance(home(), false);
    assert_eq!(board.press(Enter), Some(off));

    let mut without = plain();
    assert_eq!(change(&mut without, "codeglance"), None);
    let offer = Offer::Codeglance(Some(home()));
    assert_eq!(without.mode.front(), &Mode::Offer(offer));
    assert_eq!(without.press(Char('n')), None);
    assert!(is_on(&without, "codeglance"));
    without.press(Enter);
    let install = without.press(Char('y')).unwrap();
    assert_eq!(install, Action::InstallCodeglance(Some(home())));
    without.answer(&install, Ok("installed".into()));
    assert!(is_on(&without, "codeglance"));

    let codex = profile(AgentKind::Codex, Kind::Usual, None);
    let mut absent = board_of(vec![codex]);
    absent.seen.codeglance.installed = true;
    absent.seen.missing = [AgentKind::Codex].into();
    assert_eq!(change(&mut absent, "codeglance"), None);
    let offer = Mode::Offer(Offer::Agent(AgentKind::Codex));
    assert_eq!(absent.mode.front(), &offer);
    absent.press(Esc);
    assert!(is_on(&absent, "codeglance"));
}

/// Taking a wall down asks with what it opens; y does it and any other key
/// leaves it.
#[test]
fn what_opens_something_is_asked_first() {
    for (key, before, typed, now, opens) in [
        (Key::Confine, "on", None, "off", "outside the folder"),
        (Key::Strict, "whole", None, "off", "a guarantee"),
        (Key::SandboxCommands, "on", None, "off", "Claude's commands"),
        (Key::AllowNet, "a.org", Some("any"), "any", "any site"),
        (Key::AllowNet, "none", Some("any"), "any", "any site"),
        (
            Key::AllowMcp,
            "docs",
            Some("any"),
            "any",
            "every MCP server",
        ),
        (Key::Judge, "off", Some("codex"), "codex", "kept from"),
        (Key::Judge, "local", Some("unset"), "unset", "kept from"),
    ] {
        let name = key.name();
        let mut board = with(having(&[(key, before)]));
        let ask = |board: &mut Dashboard| {
            assert_eq!(board.press(Enter), None);
            if let Some(typed) = typed {
                wipe(board);
                type_in(board, typed);
                assert_eq!(board.press(Enter), None, "{name}");
            }
        };
        assert!(goes_to(&mut board, name));
        for no in [Char('n'), Enter, Esc] {
            ask(&mut board);
            let Mode::Confirm(Question::Set(asked, value, means)) = board.mode.front() else {
                panic!("{name} {:?}", board.mode)
            };
            assert_eq!((*asked, value.as_str()), (key, now));
            assert!(means.contains(opens), "{name}: {means}");
            let dialog = shown(&board);
            assert!(dialog.contains("y yes"), "{dialog}");
            assert_eq!(board.press(no), None);
            assert!(is_on(&board, name));
        }
        ask(&mut board);
        assert_eq!(board.press(Char('y')), Some(set(key, now)));
        assert!(is_on(&board, name));
    }
}

#[test]
fn what_closes_something_or_changes_a_list_is_not_asked() {
    for (key, before, typed, now) in [
        (Key::Confine, "off", None, "on"),
        (Key::Strict, "off", None, "on"),
        (Key::SandboxCommands, "off", None, "on"),
        (Key::AllowNet, "any", Some("none"), "none"),
        (Key::AllowNet, "any", Some("any"), "any"),
        (Key::AllowNet, "a.org", Some("a.org,b.org"), "a.org,b.org"),
        (Key::AllowMcp, "any", Some("none"), "none"),
        (Key::AllowMcp, "docs", Some("docs,git"), "docs,git"),
        (Key::Judge, "unset", Some("local"), "local"),
        (Key::Judge, "codex", Some("off"), "off"),
    ] {
        let mut board = with(having(&[(key, before)]));
        let mut action = change(&mut board, key.name());
        if let Some(typed) = typed {
            wipe(&mut board);
            type_in(&mut board, typed);
            action = board.press(Enter);
        }
        assert_eq!(action, Some(set(key, now)), "{} {before}", key.name());
    }
}

/// Nothing is in the line that opens where nothing is set, and what is asked
/// names what would be set, or that it goes.
#[test]
fn who_may_be_sent_the_files_is_typed_and_asked_about_by_name() {
    let mut board = plain();
    change(&mut board, "judge");
    let empty = Mode::Type(Field::Option(Key::Judge), String::new());
    assert_eq!(board.mode.front(), &empty);
    for (typed, asks) in [
        ("codex", "Set judge of work to codex?"),
        ("", "Take judge of work away?"),
        ("none", "Take judge of work away?"),
        ("unset", "Take judge of work away?"),
    ] {
        let mut board = with(having(&[(Key::Judge, "local")]));
        change(&mut board, "judge");
        assert_eq!(
            board.mode.front(),
            &Mode::Type(Field::Option(Key::Judge), "local".into())
        );
        wipe(&mut board);
        type_in(&mut board, typed);
        assert_eq!(board.press(Enter), None, "{typed:?}");
        let dialog = shown(&board);
        assert!(dialog.contains(asks), "{typed:?}\n{dialog}");
    }
}

const SECRETS: [(Key, &str, &str); 2] = [
    (Key::Env, "API_TOKEN=tok-5f1c,MODE=fast", "API_TOKEN=•"),
    (Key::Args, "--token=tok-5f1c,--fast", "--token=•"),
];

/// The value is on no screen: not on the row, not in the line that opens.
#[test]
fn a_secret_kept_is_not_shown_and_not_typed_over() {
    for (key, kept, _) in SECRETS {
        let mut board = with(having(&[(key, kept)]));
        assert!(goes_to(&mut board, key.name()));
        assert!(!shown(&board).contains(TOKEN));
        board.press(Enter);
        let empty = Mode::Type(Field::Option(key), String::new());
        assert_eq!(board.mode.front(), &empty, "the mask is not a value");
        let dialog = shown(&board);
        assert!(!dialog.contains(TOKEN), "{dialog}");
        assert!(dialog.contains("in place of"), "{dialog}");
        for blank in ["", "  "] {
            type_in(&mut board, blank);
            assert_eq!(board.press(Enter), None, "nothing is changed");
            assert!(is_on(&board, key.name()));
            board.press(Enter);
        }
    }
}

#[test]
fn a_secret_being_typed_is_seen_by_its_name_only() {
    for (key, typed, seen) in SECRETS {
        let mut board = plain();
        change(&mut board, key.name());
        type_in(&mut board, typed);
        let dialog = shown(&board);
        assert!(dialog.contains(seen), "{dialog}");
        assert!(!dialog.contains(TOKEN) && !dialog.contains("fast"));
        let kept = set(key, typed);
        assert_eq!(board.press(Enter), Some(kept.clone()), "it is new");
        board.answer(&kept, Err("not kept".into()));
        let again = Mode::Type(Field::Option(key), typed.into());
        assert_eq!(board.mode.front(), &again, "for another try");
        assert!(!shown(&board).contains(TOKEN));
    }
}

/// A name is what stands before the first `=` where it can be one at all.
#[test]
fn what_is_not_plainly_a_name_is_hidden_too() {
    for (key, typed, seen) in [
        (Key::Env, "secret", "••••••▏"),
        (Key::Env, "a b=c", "•••••▏"),
        (Key::Env, "=c", "••▏"),
        (Key::Env, "A=b=c,D_2=é", "A=•••,D_2=•▏"),
        (Key::Env, " A=b", "A=•▏"),
        (Key::Args, "word=x", "••••••▏"),
        (Key::Args, "--model", "•••••••▏"),
        (Key::Args, "-c=x", "-c=•▏"),
    ] {
        let mut board = plain();
        change(&mut board, key.name());
        type_in(&mut board, typed);
        let dialog = shown(&board);
        assert!(dialog.contains(&format!("│ {seen}")), "{typed}\n{dialog}");
    }
}

/// Nobody can read back what is thrown away, so that is asked about.
#[test]
fn a_list_of_secrets_is_cleared_only_on_a_yes() {
    for (key, kept, _) in SECRETS {
        for typed in ["none", ","] {
            let mut board = with(having(&[(key, kept)]));
            change(&mut board, key.name());
            type_in(&mut board, typed);
            assert_eq!(board.press(Enter), None);
            let dialog = shown(&board);
            let title = format!(" Clear {} of work? ", key.name());
            assert!(dialog.contains(&title), "{typed}\n{dialog}");
            assert_eq!(board.press(Char('n')), None);
            assert!(is_on(&board, key.name()));
            board.press(Enter);
            type_in(&mut board, typed);
            board.press(Enter);
            assert_eq!(board.press(Char('y')), Some(set(key, "none")));
        }
        // There is nothing to throw away yet, or another list in its place.
        for (kept, typed) in [("none", "none"), (kept, "NEW=1")] {
            let mut board = with(having(&[(key, kept)]));
            change(&mut board, key.name());
            type_in(&mut board, typed);
            assert_eq!(board.press(Enter), Some(set(key, typed)), "{kept}");
        }
    }
}

/// What opens from the main screen goes back to it, and is not caught by
/// the settings.
#[test]
fn a_dialog_opened_elsewhere_goes_back_there() {
    let leaving = |open: KeyCode, leave: KeyCode| {
        let mut board = plain();
        board.press(open);
        assert_ne!(board.mode, Mode::Browse, "{open:?}");
        board.press(leave);
        board.mode
    };
    for open in [
        Char('r'),
        Char('n'),
        Char('l'),
        Char('x'),
        Char('t'),
        Char('!'),
    ] {
        assert_eq!(leaving(open, Esc), Mode::Browse, "{open:?}");
    }
    let mut board = plain();
    let rename = Action::Rename(home(), "lab".into());
    board.answer(&rename, Err("taken".into()));
    assert_eq!(board.mode, Mode::Type(Field::Name, "lab".into()));
}

/// The smallest terminal that is drawn for: each row is seen while on it.
#[test]
fn every_row_is_reached_and_read_in_a_small_terminal() {
    let rows = names(&mut plain());
    for (width, height) in [(40, 12), (80, 24)] {
        let mut board = plain();
        board.press(Char(','));
        for name in &rows {
            let page = screen(&board, width, height);
            let marked = page.lines().find(|line| line.contains("│▌ "));
            let marked = marked.unwrap_or_else(|| panic!("{name}\n{page}"));
            assert!(marked.contains(name.as_str()), "{name}\n{page}");
            board.press(Down);
        }
    }
}

#[test]
fn where_there_is_room_a_help_stands_beside_its_value_and_else_under() {
    let mut board = plain();
    board.press(Char(','));
    let line = |width| {
        let page = screen(&board, width, 40);
        let at = page.lines().position(|line| line.contains("│▌ skin"));
        let lines: Vec<_> = page.lines().map(str::to_owned).collect();
        (lines[at.unwrap()].clone(), lines[at.unwrap() + 1].clone())
    };
    let help = "how this screen looks";
    let (first, _) = line(130);
    assert!(first.contains(help), "{first}");
    let (first, second) = line(80);
    assert!(!first.contains(help) && second.contains(help), "{second}");
}

/// A server's name, as the file of profiles has it, can carry codes that turn
/// the text around, and a folder's name be longer than its place.
#[test]
fn a_value_is_escaped_and_cut_to_its_column() {
    let mut board = with(NestConfig {
        base: Some(format!("/{}", "x".repeat(200)).into()),
        allow_mcp: Some(vec!["a\u{202e}b".into()]),
        ..NestConfig::default()
    });
    assert!(goes_to(&mut board, "base"));
    assert!(row(&board).contains('…'));
    let page = shown(&board);
    assert!(page.contains("  a\u{fffd}b"), "{page:?}");
    assert!(!page.contains('\u{202e}'), "{page:?}");
}
