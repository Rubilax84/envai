mod support;

use std::path::{Path, PathBuf};

use envai::core::account::{self, Account};
use envai::core::agent::AgentKind;
use envai::core::codeglance::week::Week;
use envai::core::config::NestConfig;
use envai::core::identity::{Identity, Login};
use envai::core::install::{Installed, Stamp};
use envai::core::os::THIS_COMPUTER;
use envai::core::profile::{Kind, Link, Profile};
use envai::core::registry::Record;
use envai::core::sessions::Live;
use envai::ui::dashboard::{
    Action, Board, Dashboard, Depth, Field, Glance, Here, Look, Mode, Offer, Question, Role, SKINS,
};
use envai::ui::listing::{self, Reason, Starts};
use envai::ui::palette;
use envai::ui::report;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode::{
    self, Backspace, Char, Down, Enter, Esc, PageDown, PageUp, Up,
};

const HOME: &str = "/Users/x";

fn home(name: &str) -> PathBuf {
    match name {
        "main" => Path::new(HOME).join(".claude"),
        "lab" => root("lab").join(".envai/home"),
        name => Path::new(HOME)
            .join(".claude-")
            .with_file_name(format!(".claude-{name}")),
    }
}

fn profile(name: &str, kind: Kind, signed_in: bool) -> Profile {
    Profile {
        agent: AgentKind::Claude,
        name: name.into(),
        kind,
        home: home(name),
        identity: Identity {
            login: match signed_in {
                true => Login::Held,
                false => Login::Absent,
            },
            email: Some(format!("{name}@example.com")),
            plan: Some("Team".into()),
            company: Some("Acme".into()),
        },
        record: Some(Record::default()),
        folders: Default::default(),
        is_default: kind == Kind::Usual,
    }
}

fn profiles() -> Vec<Profile> {
    console::set_colors_enabled(false);
    let mut list = vec![
        profile("main", Kind::Usual, true),
        profile("work", Kind::Found, true),
        profile("new", Kind::Made, false),
        profile("lab", Kind::Own, true),
    ];
    list[1].folders = [(root("shop"), Link::Told), (root("api"), Link::Envrc)].into();
    list[3].folders = [(root("lab"), Link::Own)].into();
    list
}

fn starts(name: &str, reason: Reason) -> Starts {
    Starts {
        profile: home(name),
        reason,
    }
}

fn here() -> Here {
    Here {
        dir: root("shop"),
        starts: vec![starts("work", Reason::Told(root("shop")))],
    }
}

fn board() -> Dashboard {
    Dashboard::new(profiles(), here(), Path::new(HOME))
}

/// The board with one of the profiles chosen.
fn on(name: &str) -> Dashboard {
    let mut board = board();
    board.rows.selected = board
        .rows
        .profiles
        .iter()
        .position(|p| p.name == name)
        .unwrap();
    board
}

fn root(name: &str) -> PathBuf {
    Path::new(HOME).join("work").join(name)
}

fn screen(board: &Dashboard, width: u16, height: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| board.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    (0..height)
        .map(|y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                + "\n"
        })
        .collect()
}

#[test]
fn opens_on_the_profile_that_starts_here() {
    assert_eq!(board().press(Enter), Some(Action::Open(home("work"))));
    let elsewhere = Here {
        dir: root("x"),
        starts: vec![starts("gone", Reason::Default)],
    };
    assert_eq!(
        Dashboard::new(profiles(), elsewhere, Path::new(HOME))
            .rows
            .selected,
        0
    );
}

#[test]
fn each_key_asks_for_its_action() {
    let press = |name: &str, key: KeyCode| on(name).press(key);
    let confine = |on| Some(Action::Confine(home("work"), on));
    assert_eq!(press("work", Char('q')), Some(Action::Quit));
    assert_eq!(press("work", Esc), None);
    assert_eq!(press("work", Char('o')), Some(Action::Own));
    assert_eq!(press("work", Char('v')), Some(Action::Update(home("work"))));
    assert_eq!(press("work", Char('d')), Some(Action::Doctor(home("work"))));
    assert_eq!(
        press("work", Char('s')),
        Some(Action::Default(home("work")))
    );
    assert_eq!(press("new", Char('l')), Some(Action::SignIn(home("new"))));
    assert_eq!(press("work", Char('c')), confine(true));
    assert_eq!(press("work", Char('z')), None);
    let mut confined = on("work");
    confined.rows.profiles[1]
        .record
        .as_mut()
        .unwrap()
        .config
        .confine = true;
    assert_eq!(confined.press(Char('c')), confine(false));
    confined.rows.profiles[1].record = None;
    assert_eq!(confined.press(Char('c')), confine(true));
}

#[test]
fn u_uses_a_profile_here_and_takes_it_back() {
    assert_eq!(on("work").press(Char('u')), Some(Action::Unuse));
    assert_eq!(on("main").press(Char('u')), Some(Action::Use(home("main"))));
    let mut api = on("work");
    api.rows.here.dir = root("api");
    assert_eq!(
        api.press(Char('u')),
        Some(Action::Use(home("work"))),
        "an .envrc is not ours"
    );
    assert!(screen(&on("work"), 110, 40).contains("u stop using here"));
    assert!(screen(&api, 110, 40).contains("u use here"));
}

/// The usual Claude is left as it is, and nothing is deleted that envai did
/// not make.
#[test]
fn a_profile_is_asked_only_for_what_it_can_do() {
    for key in ['l', 'v', 'd', 'c', 'b', 'x'] {
        let mut usual = on("main");
        assert_eq!(usual.press(Char(key)), None, "{key}");
        assert_eq!(usual.mode, Mode::Browse, "{key}");
    }
    assert_eq!(
        on("lab").press(Char('s')),
        None,
        "it works in one folder only"
    );
    for (name, offered) in [
        ("main", false),
        ("work", true),
        ("new", true),
        ("lab", true),
    ] {
        let mut board = on(name);
        board.press(Char('x'));
        let asked = board.mode == Mode::Confirm(Question::Remove);
        assert_eq!(asked, offered, "{name}");
        assert_eq!(
            screen(&on(name), 110, 40).contains("x remove"),
            offered,
            "{name}"
        );
    }
    for (name, key, offered) in [
        ("main", "l sign", false),
        ("main", "b base", false),
        ("main", "s use everywhere else", false),
        ("work", "s use everywhere else", true),
        ("lab", "s use everywhere else", false),
        ("work", "l sign out", true),
        ("new", "l sign in", true),
    ] {
        assert_eq!(
            screen(&on(name), 110, 40).contains(key),
            offered,
            "{name} {key}"
        );
    }
}

#[test]
fn the_list_stops_at_both_ends() {
    let mut board = board();
    for _ in 0..5 {
        board.press(Char('j'));
        board.press(Down);
    }
    assert_eq!(board.rows.selected, 3);
    for _ in 0..5 {
        board.press(Char('k'));
        board.press(Up);
    }
    assert_eq!(board.rows.selected, 0);
}

#[test]
fn a_name_is_typed_in_a_dialog() {
    let mut board = on("work");
    assert_eq!(board.press(Char('r')), None);
    assert_eq!(board.mode, Mode::Type(Field::Name, "work".into()));
    assert_eq!(board.press(Enter), None, "the same name changes nothing");
    board.press(Char('r'));
    board.press(Backspace);
    board.press(Char('q'));
    board.press(Down);
    let text = screen(&board, 100, 24);
    assert!(
        text.contains("Rename work") && text.contains("worq▏"),
        "{text}"
    );
    assert_eq!(
        board.press(Enter),
        Some(Action::Rename(home("work"), "worq".into()))
    );
    assert_eq!(board.mode, Mode::Browse);
    board.press(Char('r'));
    assert_eq!(board.press(Esc), None);
    assert_eq!(board.mode, Mode::Browse);
}

#[test]
fn a_new_profile_and_a_base_are_typed_too() {
    let mut board = on("work");
    board.press(Char('n'));
    assert!(screen(&board, 100, 24).contains("Name of the new profile"));
    board.press(Char('x'));
    assert_eq!(board.press(Enter), Some(Action::Add("x".into())));
    board.rows.profiles[1].record.as_mut().unwrap().config.base = Some("/Users/x/base".into());
    board.press(Char('b'));
    assert_eq!(board.mode, Mode::Type(Field::Base, "~/base".into()));
    assert!(screen(&board, 100, 24).contains("Base of work: shared skills and rules"));
    assert_eq!(
        board.press(Enter),
        Some(Action::Base(home("work"), "~/base".into()))
    );
    board.mode = Mode::Type(Field::Base, "a".repeat(80) + "end");
    assert!(
        screen(&board, 100, 24).contains("aend▏"),
        "the end stays in sight"
    );
    let mut empty = Dashboard::new(Vec::new(), here(), Path::new(HOME));
    empty.press(Char('n'));
    empty.press(Char('y'));
    assert_eq!(empty.press(Enter), Some(Action::Add("y".into())));
}

#[test]
fn a_name_is_not_made_of_nothing() {
    for key in ['n', 'r'] {
        let mut board = on("new");
        board.press(Char(key));
        for _ in 0..9 {
            board.press(Backspace);
        }
        assert_eq!(board.press(Enter), None, "{key}");
        assert!(
            matches!(board.mode, Mode::Type(_, _)),
            "{key}: it still asks"
        );
    }
    let mut base = on("work");
    base.press(Char('b'));
    let none = Some(Action::Base(home("work"), String::new()));
    assert_eq!(base.press(Enter), none, "no base is an answer");
}

#[test]
fn signing_out_needs_a_y_and_signing_in_does_not() {
    for (key, action) in [
        (Char('y'), Some(Action::SignOut(home("work")))),
        (Enter, None),
        (Esc, None),
        (Char('l'), None),
    ] {
        let mut board = on("work");
        assert_eq!(board.press(Char('l')), None);
        let text = screen(&board, 100, 24);
        assert!(
            text.contains("Sign out of work?") && text.contains("y sign out"),
            "{text}"
        );
        assert_eq!(board.press(key), action);
        assert_eq!(board.mode, Mode::Browse);
    }
}

#[test]
fn only_what_would_change_something_is_offered() {
    let mut other = on("work");
    other.rows.profiles[1].is_default = true;
    assert_eq!(other.press(Char('s')), None);
    assert!(!screen(&other, 110, 40).contains("s use everywhere else"));
    let lab = |dir: &str, starts_it: bool| {
        let mut board = on("lab");
        board.rows.here.dir = root(dir);
        board.rows.here.starts = vec![starts(
            if starts_it { "lab" } else { "work" },
            Reason::Default,
        )];
        board
    };
    for (dir, starts_it, offered) in [
        ("shop", false, false),
        ("lab", true, false),
        ("lab", false, true),
    ] {
        let mut board = lab(dir, starts_it);
        let action = offered.then(|| Action::Use(home("lab")));
        assert_eq!(
            screen(&board, 110, 40).contains("u use here"),
            offered,
            "{dir}"
        );
        assert_eq!(board.press(Char('u')), action, "{dir} {starts_it}");
    }
}

#[test]
fn what_does_not_fit_is_a_page_key_away() {
    let mut board = on("work");
    let text = screen(&board, 110, 23);
    assert!(
        text.contains("(this folder)") && !text.contains("Parents"),
        "{text}"
    );
    assert!(text.contains("pgdn 12 more lines"), "{text}");
    board.press(PageDown);
    board.press(PageDown);
    board.press(PageDown);
    let text = screen(&board, 110, 23);
    assert!(
        text.contains("Parents") && text.contains("pgup back"),
        "{text}"
    );
    board.press(PageUp);
    assert!(
        !screen(&board, 110, 23).contains("Parents"),
        "past the end is no further than the end"
    );
    board.press(PageDown);
    screen(&board, 110, 23);
    board.press(Down);
    board.press(Up);
    assert!(
        screen(&board, 110, 23).contains("(this folder)"),
        "another profile is read from its top"
    );
    board.press(PageDown);
    board.press(PageDown);
    board.press(PageDown);
    board.rows.reload(profiles(), here());
    assert!(
        screen(&board, 110, 23).contains("Parents"),
        "the same one stays where it was"
    );
    let text = screen(&on("work"), 110, 24);
    assert!(text.contains("pgdn 11 more lines"), "{text}");
    let one = (24..36).any(|height| {
        let mut board = on("work");
        (0..4).any(|_| {
            board.press(PageDown);
            screen(&board, 110, height).contains("pgdn 1 more line ")
        })
    });
    assert!(one, "the singular is said too");
    let text = screen(&on("work"), 110, 36);
    assert!(!text.contains("pgdn") && !text.contains("pgup"), "{text}");
}

#[test]
fn the_list_is_tight_before_it_is_cut_and_says_when_it_is() {
    let list = |height: u16| -> Vec<String> {
        let shown = screen(&board(), 110, height);
        shown
            .lines()
            .map(|line| line.chars().take(30).collect())
            .collect()
    };
    let row = |lines: &[String], name: &str| {
        lines
            .iter()
            .position(|line| line.contains(&format!("○ {name}")))
            .unwrap_or_else(|| panic!("{name}\n{}", lines.join("\n")))
    };
    let airy = list(24);
    assert_eq!(row(&airy, "work") - row(&airy, "main"), 3, "air between");
    let tight = list(16);
    assert_eq!(row(&tight, "work") - row(&tight, "main"), 2, "no air");
    assert!(tight.iter().all(|line| !line.contains('↓')));
    let compact = list(14);
    for name in ["main", "work", "new", "lab"] {
        assert_eq!(
            row(&compact, name) - row(&compact, "main"),
            match name {
                "main" => 0,
                "work" => 1,
                "new" => 2,
                _ => 3,
            }
        );
    }
    let main = &compact[row(&compact, "main")];
    assert!(
        main.contains("Claude Team"),
        "one line each, plan beside\n{main}"
    );
    assert!(compact.iter().all(|line| !line.contains('↓')));
    let mut many = profiles();
    many.extend((0..6).map(|n| profile(&format!("extra{n}"), Kind::Made, true)));
    let mut crowded = board();
    crowded.rows.reload(many, here());
    let shown = screen(&crowded, 110, 6);
    let cut: String = shown
        .lines()
        .map(|l| l.chars().take(30).collect::<String>() + "\n")
        .collect();
    assert!(cut.contains('↑') && cut.contains('↓'), "{cut}");
}

#[test]
fn a_long_message_is_read_whole() {
    let mut board = board();
    let words: Vec<String> = (0..30).map(|n| format!("word{n}")).collect();
    board.message = Some(Err(words.join(" ")));
    let text = screen(&board, 80, 30);
    assert!(text.contains("word0") && text.contains("word29"), "{text}");
    board.message = Some(Ok("one\ntwo\u{1b}]0;x\u{7}\u{202e}".into()));
    let text = screen(&board, 80, 30);
    assert!(text.contains(" one ") && text.contains(" two"), "{text}");
    assert!(!text.contains(['\u{1b}', '\u{7}', '\u{202e}']), "{text:?}");
    assert!(text.contains("two\u{fffd}"), "{text:?}");
    board.message = Some(Err("line\n".repeat(40)));
    let text = screen(&board, 80, 30);
    assert!(
        text.contains("uses work") && text.contains("q quit"),
        "{text}"
    );
    assert_eq!(text.matches(" line ").count(), 4, "{text}");
}

#[test]
fn a_long_folder_gives_way_to_the_profiles_name() {
    let mut board = board();
    board.rows.here.dir = root(&"deep/".repeat(40)).join("last");
    let text = screen(&board, 60, 30);
    assert!(
        text.contains("…") && text.contains("/last uses work"),
        "{text}"
    );
    board.rows.here.dir = root("shop");
    assert!(screen(&board, 60, 30).contains(" ~/work/shop uses work"));
}

#[test]
fn details_that_do_not_fit_go_under() {
    let list = |line| {
        plain(&listing::list(
            &profiles(),
            &[starts("x", Reason::Default)],
            &Live::new(),
            &Default::default(),
            Path::new(HOME),
            line,
        ))
    };
    let whole = "● work  [Claude Team]  work@example.com  Acme\n";
    assert!(list(whole.trim().chars().count()).contains(whole));
    assert!(list(whole.trim().chars().count() - 1).contains("work@example.com\n  Acme\n  ├"));
    assert!(
        list(1).contains("○ new   [Claude]       not signed in\n  not used"),
        "nothing to put under"
    );
}

#[test]
fn every_profile_can_be_told_apart_before_it_is_chosen() {
    let list = profiles();
    let names = listing::name_width(&list);
    let say = |n: usize| plain(&listing::choice(n, &list[n], names));
    assert_eq!(say(1), "work  work@example.com  Claude Team");
    assert_eq!(say(2), "new   not signed in  Claude");
}

#[test]
fn a_choice_is_read_before_and_after_it_is_made() {
    use cliclack::{Theme, ThemeState};
    profiles();
    let say = |state: ThemeState, selected, hint| {
        envai::ui::theme::NestTheme.radio_item(&state, selected, "work", hint)
    };
    let asking = || ThemeState::Active;
    let failed = || ThemeState::Error("x".into());
    assert!(say(asking(), true, "why").ends_with(" work  why"));
    assert!(say(asking(), true, "").ends_with(" work"));
    assert!(say(asking(), false, "why").ends_with(" work"));
    assert_eq!(say(failed(), false, "why"), "work");
    assert_eq!(say(ThemeState::Submit, true, "why"), "work");
    for state in [ThemeState::Submit, ThemeState::Cancel] {
        assert_eq!(say(state, false, "why"), "");
    }
}

/// WCAG 2.1, 1.4.3: 4.5 to 1 for text.
#[test]
fn every_colour_reads_as_text_on_its_background() {
    fn channel(n: u8) -> f64 {
        let level = [0.0, 95.0, 135.0, 175.0, 215.0, 255.0][usize::from(n)] / 255.0;
        if level <= 0.03928 {
            level / 12.92
        } else {
            ((level + 0.055f64) / 1.055).powf(2.4)
        }
    }
    fn light(code: u8) -> f64 {
        if code >= 232 {
            let level = f64::from(8 + 10 * (code - 232)) / 255.0;
            return ((level + 0.055) / 1.055).powf(2.4);
        }
        let n = code - 16;
        0.2126 * channel(n / 36) + 0.7152 * channel(n / 6 % 6) + 0.0722 * channel(n % 6)
    }
    fn contrast(a: u8, b: u8) -> f64 {
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    for (palette, background) in [(palette::DARK, 16), (palette::LIGHT, 231)] {
        let words = [palette.straw, palette.moss, palette.clay];
        for code in words.iter().chain(&palette.hues) {
            let ratio = contrast(*code, background);
            assert!(ratio >= 4.5, "{code} on {background}: {ratio:.2}");
        }
        if let Some(cap) = palette.cap {
            for code in palette.hues.iter().chain([&palette.straw]) {
                let ratio = contrast(*code, cap);
                assert!(ratio >= 4.5, "a key {code} on {cap}: {ratio:.2}");
            }
        }
        for code in palette.hues {
            let ratio = contrast(palette.ink, code);
            assert!(ratio >= 4.5, "{} on {code}: {ratio:.2}", palette.ink);
        }
        let mut hues = palette.hues.to_vec();
        hues.dedup();
        hues.sort();
        hues.dedup();
        assert_eq!(hues.len(), 8, "a colour of its own for each");
    }
}

#[test]
fn the_terminal_decides_and_a_silent_one_is_dark() {
    use terminal_colorsaurus::ThemeMode::{Dark, Light};
    assert_eq!(palette::of(Some(Light)), &palette::LIGHT);
    assert_eq!(palette::of(Some(Dark)), &palette::DARK);
    assert_eq!(palette::of(None), &palette::DARK);
    assert_eq!(
        palette::current(),
        &palette::DARK,
        "nobody is asked without a terminal"
    );
    assert_eq!(palette::hue(9), palette::DARK.hues[1]);
}

#[test]
fn removal_needs_a_y() {
    for (key, action) in [
        (Char('y'), Some(Action::Remove(home("new")))),
        (Enter, None),
        (Esc, None),
        (Char('n'), None),
    ] {
        let mut board = on("new");
        board.press(Char('x'));
        let shown = screen(&board, 100, 24);
        assert!(
            shown.contains("Remove new?")
                && shown.contains("It signs out and goes to the Trash.")
                && !shown.contains("did not make"),
            "{shown}"
        );
        assert_eq!(board.press(key), action);
        assert_eq!(board.mode, Mode::Browse);
    }
    let mut found = on("work");
    found.press(Char('x'));
    let shown = screen(&found, 100, 24);
    assert!(
        shown.contains("Remove work?")
            && shown.contains("envai did not make ~/.claude-work")
            && shown.contains("y remove"),
        "{shown}"
    );
    assert_eq!(found.press(Char('y')), Some(Action::Remove(home("work"))));
    assert_eq!(found.mode, Mode::Browse);
}

#[test]
fn an_empty_board_offers_only_what_works() {
    let mut empty = Dashboard::new(Vec::new(), here(), Path::new(HOME));
    for key in [Enter, Up, Down]
        .into_iter()
        .chain("lusrvcbxd".chars().map(Char))
    {
        assert_eq!(empty.press(key), None, "{key:?}");
        assert_eq!(empty.mode, Mode::Browse);
    }
    let text = screen(&empty, 80, 20);
    assert!(
        text.contains("Press n to make one") && !text.contains("enter open"),
        "{text}"
    );
}

#[test]
fn a_reload_stays_on_the_same_profile() {
    let mut board = on("lab");
    let mut fewer = profiles();
    fewer.remove(1);
    let elsewhere = Here {
        dir: root("x"),
        starts: vec![starts("main", Reason::Default)],
    };
    board.rows.reload(fewer, elsewhere.clone());
    assert_eq!((board.rows.selected, &board.rows.here), (2, &elsewhere));
    board
        .rows
        .reload(vec![profile("main", Kind::Usual, true)], here());
    assert_eq!(board.rows.selected, 0, "it is gone");
    board.rows.reload(Vec::new(), here());
    assert_eq!(board.rows.selected, 0);
}

#[test]
fn a_message_stays_until_the_next_key() {
    let mut board = board();
    board.message = Some(Ok("\u{1b}[32m✓\u{1b}[0m Signed in".into()));
    assert!(screen(&board, 100, 24).contains(" ✓ Signed in "));
    board.message = Some(Err("It failed".into()));
    assert!(screen(&board, 100, 24).contains("✗ It failed"));
    board.press(Down);
    assert!(board.message.is_none());
}

#[test]
fn everything_that_matters_is_on_screen_wide_and_narrow() {
    for (width, height) in [(120, 40), (80, 30), (60, 36), (44, 40)] {
        let text = screen(&board(), width, height);
        for part in ["envai 0.", "uses work", "main", "lab", "q quit"] {
            assert!(text.contains(part), "{part} at {width}x{height}\n{text}");
        }
    }
    for (width, height) in [(120, 70), (80, 70)] {
        let text = screen(&board(), width, height);
        for part in [
            "new",
            "not signed in",
            "work@example.com",
            "Acme",
            "~/.claude-work",
            "├ ~/work/api  by .envrc",
            "╰ ~/work/shop  (this folder)",
        ] {
            assert!(text.contains(part), "{part} at {width}x{height}\n{text}");
        }
    }
    for (width, height) in [(10, 4), (1, 1), (200, 60)] {
        for mode in [
            Mode::Browse,
            Mode::Confirm(Question::Remove),
            Mode::Confirm(Question::SignOut),
            Mode::Type(Field::Name, "x".into()),
        ] {
            let mut board = board();
            board.mode = mode;
            screen(&board, width, height);
        }
    }
    let usual = screen(&on("main"), 110, 40);
    assert!(
        usual.contains("leaves it as it is") && usual.contains("everywhere else"),
        "{usual}"
    );
    assert!(!usual.contains("Parents"));
    assert!(screen(&on("new"), 110, 40).contains("Not used in any folder"));
    assert!(
        !screen(&on("new"), 110, 40).contains("Acme"),
        "an old login says nothing"
    );
}

#[test]
fn a_key_is_never_parted_from_its_word() {
    for width in 44..130 {
        let text = screen(&board(), width, 40);
        for pair in [
            "enter open",
            "u stop using here",
            "r rename",
            "s use everywhere else",
            "l sign out",
            "b base",
            "c confine",
            "v update",
            "d doctor",
            "n new",
            "o own login",
            "q quit",
        ] {
            assert!(text.contains(pair), "{pair} at {width}\n{text}");
        }
    }
}

#[test]
fn the_list_says_who_is_where() {
    let list = |starts| {
        plain(&listing::list(
            &profiles(),
            &[starts],
            &Live::new(),
            &Default::default(),
            Path::new(HOME),
            usize::MAX,
        ))
    };
    let text = list(starts("work", Reason::Told(root("shop"))));
    assert!(
        text.starts_with("╰●●●●╯ envai  4 profiles\n\n● main"),
        "{text}"
    );
    assert!(text.contains("● work  [Claude Team]  work@example.com  Acme\n  ├ ~/work/api  by .envrc\n  ╰ ~/work/shop  ◀ you are here\n"), "{text}");
    assert!(
        text.contains("○ new   [Claude]       not signed in\n  not used in any folder\n"),
        "{text}"
    );
    assert!(text.contains("  ╰ ~/work/lab  its own login"), "{text}");
    assert_eq!(text.matches("you are here").count(), 1);
    for (reason, line) in [
        (
            Reason::Terminal(Some(root("api"))),
            "├ ~/work/api  by .envrc  ◀ you are here",
        ),
        (Reason::Told(root("shop")), "╰ ~/work/shop  ◀ you are here"),
    ] {
        let text = list(starts("work", reason));
        assert!(
            text.contains(line) && text.matches("◀").count() == 1,
            "{text}"
        );
    }
    let named = list(starts("work", Reason::Terminal(None)));
    assert!(
        named.contains("╰ this terminal (CLAUDE_CONFIG_DIR)  ◀ you are here")
            && named.matches('◀').count() == 1,
        "the terminal names it, no folder: {named}"
    );
    let usual = list(starts("main", Reason::Default));
    assert!(
        usual.contains("╰ everywhere else  ◀ you are here"),
        "{usual}"
    );
    let told = list(starts("main", Reason::Told(root("x"))));
    assert!(!told.contains("everywhere else  ◀"), "{told}");
    let one = listing::list(
        &profiles()[..1],
        &[starts("x", Reason::Default)],
        &Live::new(),
        &Default::default(),
        Path::new(HOME),
        usize::MAX,
    );
    assert!(plain(&one).contains("1 profile\n"));
}

#[test]
fn the_details_say_what_was_set() {
    let mut work = profiles().remove(1);
    work.record = Some(Record {
        agent: AgentKind::Claude,
        config: NestConfig {
            base: Some("/Users/x/team".into()),
            confine: true,
            ..Default::default()
        },
        installed: Some(Installed {
            version: "2.1.330".parse().unwrap(),
            sha256: String::new(),
            stamp: Stamp {
                size: 0,
                inode: 0,
                ctime: 0,
                ctime_nanos: 0,
            },
        }),
    });
    let details = listing::details(&work, Path::new(HOME));
    assert_eq!(
        details,
        ["Acme", "Claude 2.1.330", "base ~/team", "confined"]
    );
}

#[test]
fn current_says_what_starts_and_why() {
    let say = |name: &str, reason, cwd: &str| {
        let starts = starts(name, reason);
        plain(&listing::current(
            &profiles(),
            &starts,
            &root(cwd),
            Path::new(HOME),
        ))
    };
    assert_eq!(
        say("work", Reason::Told(root("shop")), "shop"),
        "● work  [Claude Team]  work@example.com\n  in ~/work/shop: this folder uses it"
    );
    for (name, reason, why) in [
        (
            "work",
            Reason::Told(root("shop")),
            "~/work/shop uses it, with all in it",
        ),
        ("lab", Reason::Own(root("lab")), "it lives in ~/work/lab"),
        ("main", Reason::Default, "no other profile is used here"),
        (
            "work",
            Reason::Terminal(Some(root("api"))),
            "~/work/api/.envrc says so",
        ),
        (
            "work",
            Reason::Terminal(None),
            "this terminal sets CLAUDE_CONFIG_DIR",
        ),
    ] {
        let text = say(name, reason, "x/y");
        assert!(text.ends_with(&format!("in ~/work/x/y: {why}")), "{text}");
    }
    assert!(say("new", Reason::Default, "x").starts_with("● new  [Claude]  not signed in\n"));
    assert!(say("gone", Reason::Terminal(None), "x").starts_with("● ~/.claude-gone  in "));
}

#[test]
fn versions_are_newest_first_with_their_users() {
    let version = |raw: &str| raw.parse().unwrap();
    let listed = listing::versions(
        &[
            (version("2.1.99"), vec![]),
            (version("2.1.330"), vec!["work".into(), "lab".into()]),
            (version("2.1.330-beta"), vec![]),
        ]
        .into(),
    );
    assert_eq!(
        plain(&listed),
        "● 2.1.330       work, lab\n○ 2.1.330-beta  not used\n○ 2.1.99        not used"
    );
    assert!(listing::versions(&Default::default()).contains("envai add"));
}

fn plain(text: &str) -> String {
    console::strip_ansi_codes(text).into_owned()
}

#[test]
fn enter_keeps_the_base_and_none_drops_it() {
    use envai::ui::wizard::answer;
    assert_eq!(answer("", None), None);
    assert_eq!(answer("", Some("~/base")), Some("~/base".into()));
    assert_eq!(answer("none", Some("~/base")), None);
    assert_eq!(answer(" ~/new ", Some("~/base")), Some("~/new".into()));
}

#[test]
fn the_account_is_read_whatever_claude_adds_to_it() {
    let read = account::parse(br#"{"loggedIn":true,"email":"a@b.c","orgName":"Org","subscriptionType":"max","new":1,"loginExpiresAt":null}"#).unwrap();
    assert_eq!(read.label(), "a@b.c");
    assert_eq!(read.plan().unwrap(), "max · Org");
    let key = account::parse(br#"{"loggedIn":true,"authMethod":"api_key"}"#).unwrap();
    assert_eq!(key.label(), "api_key");
    assert_eq!(key.plan(), None);
    assert_eq!(
        Account {
            logged_in: Some(true),
            ..Default::default()
        }
        .label(),
        "signed in"
    );
    assert_eq!(
        account::parse(br#"{"loggedIn":false,"email":"old@b.c"}"#)
            .unwrap()
            .label(),
        "not signed in"
    );
    assert!(account::parse(b"Not logged in").is_err());
}

#[test]
fn without_a_nest_the_way_to_the_nearest_is_shown() {
    let home = Path::new(HOME);
    let roots: Vec<PathBuf> = ["a", "b", "my c", "d", "e"].map(root).into();
    let say = |n: usize| {
        report::no_nest(
            &roots[..n].iter().map(PathBuf::as_path).collect::<Vec<_>>(),
            home,
        )
    };
    assert_eq!(
        say(0),
        "no profile is used in this folder. Choose one with envai use"
    );
    assert_eq!(
        say(1),
        "no profile is used in this folder. There is one below:\n    cd ~/work/a\n  Or choose one for this folder with envai use"
    );
    let three = say(3);
    assert!(
        three.contains("The nearest are below:\n    cd ~/work/a\n    cd ~/work/b\n"),
        "{three}"
    );
    assert!(
        three.contains("    cd '/Users/x/work/my c'\n  Or choose"),
        "{three}"
    );
    let five = say(5);
    assert!(
        five.contains("  and 2 more: envai list\n") && !five.contains("work/d"),
        "{five}"
    );
}

#[test]
fn reports_say_what_is_set() {
    let home = Path::new(HOME);
    let config = NestConfig {
        base: Some("/Users/x/base".into()),
        confine: true,
        inherit: true,
        ..Default::default()
    };
    let record = Record {
        agent: AgentKind::Claude,
        config,
        installed: None,
    };
    let facts = report::facts(
        &record,
        &Account {
            logged_in: Some(true),
            email: Some("a@b.c".into()),
            ..Default::default()
        },
        std::time::SystemTime::now(),
        home,
    );
    let value = |label: &str| {
        facts
            .iter()
            .find(|(l, _)| *l == label)
            .map(|(_, v)| v.clone())
            .unwrap()
    };
    assert_eq!(value("Account"), "a@b.c");
    assert_eq!(value("Claude"), "installed on the first start (usual)");
    assert_eq!(value("Base"), "~/base");
    assert_eq!(value("Files"), "only this folder and the base");
    assert_eq!(value("Parents"), "their CLAUDE.md is read");
    let settings = report::settings(&NestConfig::default(), home);
    assert!(settings.contains("channel") && settings.contains("usual"));
}

#[test]
fn what_a_profile_may_touch_is_told_as_it_is() {
    let told = |base: bool, allow: &[&str], confine: bool| {
        let record = Record {
            agent: AgentKind::Claude,
            config: NestConfig {
                base: base.then(|| "/Users/x/base".into()),
                allow_read: allow.iter().map(Into::into).collect(),
                confine,
                ..Default::default()
            },
            installed: None,
        };
        report::settings_facts(&record, Path::new(HOME))
    };
    let files = |base, allow: &[&str], confine| {
        let facts = told(base, allow, confine);
        facts.into_iter().find(|fact| fact.0 == "Files").unwrap().1
    };
    assert_eq!(files(true, &["/a"], false), "no limit");
    let held = Record {
        agent: AgentKind::Claude,
        config: NestConfig {
            sandbox_commands: true,
            allow_read: vec!["/a".into()],
            allow_edit: vec!["/b".into()],
            allow_net: Some(vec!["example.com".into()]),
            ..Default::default()
        },
        installed: None,
    };
    let facts = report::settings_facts(&held, Path::new(HOME));
    let has = |label: &str, said: &str| facts.iter().any(|(l, v)| *l == label && v == said);
    assert!(
        has("Sites", "only example.com") && has("", "edit /b"),
        "{facts:?}"
    );
    assert!(
        !has("", "read /a"),
        "it counts with confine only: {facts:?}"
    );
    assert_eq!(files(false, &[], true), "only this folder");
    assert_eq!(files(true, &[], true), "only this folder and the base");
    let recalling = |confine| {
        let config = NestConfig {
            confine,
            allow_recall: true,
            ..Default::default()
        };
        report::files(&config)
    };
    assert_eq!(recalling(true), "only this folder and its earlier sessions");
    assert_eq!(recalling(false), "no limit");
    assert_eq!(
        files(false, &["/a"], true),
        "only this folder and 1 to read"
    );
    assert_eq!(
        files(true, &["/a", "/b"], true),
        "only this folder, the base and 2 to read"
    );
    let edit = |base: bool, read: &[&str], edit: &[&str]| {
        let config = NestConfig {
            base: base.then(|| "/b".into()),
            allow_read: read.iter().map(Into::into).collect(),
            allow_edit: edit.iter().map(Into::into).collect(),
            confine: true,
            ..Default::default()
        };
        report::files(&config)
    };
    assert_eq!(edit(false, &[], &["/a"]), "only this folder and 1 to edit");
    assert_eq!(
        edit(true, &["/a"], &["/b", "/c"]),
        "only this folder, the base, 2 to edit and 1 to read"
    );
    let named = |confine: bool| {
        let record = Record {
            agent: AgentKind::Claude,
            config: NestConfig {
                allow_read: vec![root("docs")],
                allow_edit: vec![root("shop"), root("api")],
                confine,
                ..Default::default()
            },
            installed: None,
        };
        let facts = report::settings_facts(&record, Path::new(HOME));
        let names = facts.into_iter().filter(|fact| fact.0.is_empty());
        names.map(|fact| fact.1).collect::<Vec<_>>()
    };
    let each = ["edit ~/work/shop", "edit ~/work/api", "read ~/work/docs"];
    assert_eq!(named(true), each);
    assert!(
        named(false).is_empty(),
        "nothing is shut, so nothing is opened"
    );
    let facts = told(false, &[], false);
    assert!(facts.contains(&("Base", "none".into())));
    assert!(facts.contains(&("Parents", "not read".into())));
}

#[test]
fn each_setting_explains_itself_where_there_is_room() {
    let board = on("work");
    let tall = screen(&board, 110, 70);
    for label in ["Claude", "Base", "Files", "Parents"] {
        let means = report::meaning(label).unwrap();
        assert!(tall.contains(means), "{label}\n{tall}");
    }
    assert_eq!(report::meaning("Account"), None);
    let fits = |height: u16| !screen(&board, 110, height).contains("pgdn");
    let explained = |height: u16| screen(&board, 110, height).contains("profiles share.");
    let least = (24..70).find(|height| fits(*height)).unwrap();
    assert!(!explained(least + 3), "what is set comes first");
    assert!(explained(least + 4), "the first height all four lines fit");
    assert!(!screen(&on("main"), 110, 70).contains("profiles share."));
    let record = Record {
        agent: AgentKind::Claude,
        config: NestConfig {
            base: Some("/Users/x/base".into()),
            ..Default::default()
        },
        installed: None,
    };
    let mut list = profiles();
    for profile in &mut list {
        profile.record = Some(record.clone());
    }
    let mut board = on("work");
    board.rows.reload(list, here());
    let text = screen(&board, 110, 70);
    let at = |what: &str| text.find(what).unwrap_or_else(|| panic!("{what}\n{text}"));
    assert!(
        at("~/base") < at("nothing to share") && at("nothing to share") < at("profiles share.")
    );
    assert!(at("profiles share.") < at("Files"));
    assert!(at("Parents") < at("folders above."));
}

/// Seen from a Claude under `confine`.
#[test]
fn an_unseen_login_is_called_so_everywhere() {
    const SAID: &str = "login cannot be seen from here";
    let mut list = profiles();
    list[1].identity.login = Login::Unseen;
    let starts = here().starts;
    let cwd = root("shop");
    let home = Path::new(HOME);
    assert!(envai::ui::listing::current(&list, &starts[0], &cwd, home).contains(SAID));
    let listed =
        envai::ui::listing::list(&list, &starts, &Live::new(), &Default::default(), home, 200);
    assert!(
        listed.contains("○ work  ") && listed.contains(SAID),
        "{listed}"
    );
    assert!(
        !listed.contains("work@example.com"),
        "an old address says nothing"
    );
    let json = envai::ui::listing::json(&list, &Live::new());
    let said: Vec<_> = (0..3).map(|n| json[n]["signedIn"].clone()).collect();
    assert_eq!(said, [true.into(), serde_json::Value::Null, false.into()]);
    let mut board = on("work");
    board.rows.reload(list, here());
    let text = screen(&board, 110, 30);
    assert_eq!(text.matches(SAID).count(), 1, "beside the list\n{text}");
    assert!(text.contains("login not seen"), "in the list\n{text}");
    assert!(
        text.contains("l sign in") && !text.contains("Acme"),
        "{text}"
    );
}

#[test]
fn claudes_no_is_doubted_where_the_login_cannot_be_seen() {
    let says = |text: &str, login| account::parse(text.as_bytes()).unwrap().doubted(login);
    let no = r#"{"loggedIn":false}"#;
    let yes = r#"{"loggedIn":true,"email":"a@b.c"}"#;
    assert_eq!(
        says(no, Login::Unseen).label(),
        "login cannot be seen from here"
    );
    assert_eq!(says(no, Login::Absent).label(), "not signed in");
    assert_eq!(says(no, Login::Held).label(), "not signed in");
    assert_eq!(says(yes, Login::Unseen).label(), "a@b.c");
    let identity = |login| Identity {
        login,
        ..Default::default()
    };
    for (login, label) in [
        (Login::Held, "signed in"),
        (Login::Absent, "not signed in"),
        (Login::Unseen, "login cannot be seen from here"),
    ] {
        assert_eq!(Account::from(identity(login)).label(), label);
    }
}

#[test]
fn a_status_says_where_the_profile_is() {
    let nest = envai::core::nest::Nest::at(&root("shop"));
    let account = Account {
        logged_in: Some(true),
        email: Some("a@b.c".into()),
        subscription_type: Some("max".into()),
        ..Default::default()
    };
    let home = Path::new(HOME);
    let now = std::time::SystemTime::now();
    let page = report::status("shop", &nest, &Record::default(), &account, None, home, now);
    let at = |what: &str| page.find(what).unwrap_or_else(|| panic!("{what}\n{page}"));
    assert!(at("Plan") < at("~/work/shop/.envai/home") && at("Home") < at("Claude "));
    assert!(!page.contains("GitHub"), "{page}");
    let page = report::status(
        "shop",
        &nest,
        &Record::default(),
        &account,
        Some("octo"),
        home,
        now,
    );
    let at = |what: &str| page.find(what).unwrap_or_else(|| panic!("{what}\n{page}"));
    assert!(at("Home") < at("GitHub") && at("GitHub") < at("Claude "));
    assert!(page.contains("octo, only this profile's"), "{page}");
    let usual = report::usual_status("main", &home.join(".claude"), &account, home);
    for said in ["main", "a@b.c", "max", "~/.claude\n", "leaves it as it is"] {
        assert!(usual.contains(said), "{said}\n{usual}");
    }
}

#[test]
fn a_newer_envai_is_offered_only_when_it_is_out() {
    let mut board = board();
    assert_eq!(board.press(Char('e')), None);
    assert!(!screen(&board, 100, 24).contains("upgrade envai"));
    board.seen.newer = Some("9.0.0".parse().unwrap());
    for width in [100, 60] {
        let shown = screen(&board, width, 30);
        let header = format!("envai {}  9.0.0 is out", env!("CARGO_PKG_VERSION"));
        assert!(shown.contains(&header), "{shown}");
        assert!(shown.contains("e upgrade envai"), "{shown}");
    }
    assert_eq!(board.press(Char('e')), Some(Action::Upgrade));
}

#[test]
fn an_envai_installed_under_the_dashboard_is_offered_to_restart_into() {
    let mut board = board();
    board.seen.newer = Some("0.6.0".parse().unwrap());
    board.seen.installed = Some("0.6.0".parse().unwrap());
    for width in [100, 60] {
        let shown = screen(&board, width, 30);
        let header = format!("envai {}  0.6.0 is installed", env!("CARGO_PKG_VERSION"));
        assert!(shown.contains(&header), "{shown}");
        assert!(shown.contains("e restart envai"), "{shown}");
        assert!(!shown.contains("is out") && !shown.contains("upgrade envai"));
    }
    assert_eq!(board.press(Char('e')), Some(Action::Restart));
}

#[test]
fn sites_are_typed_and_shown_while_confined() {
    let with = |confine: bool, allow_net: Option<&[&str]>| {
        let mut board = on("work");
        let sites = allow_net.map(|sites| sites.iter().map(|site| site.to_string()).collect());
        let selected = board.rows.selected;
        board.rows.profiles[selected].record = Some(Record {
            agent: AgentKind::Claude,
            config: NestConfig {
                confine,
                allow_net: sites,
                ..Default::default()
            },
            installed: None,
        });
        board
    };
    for (allow_net, shown, typed) in [
        (None, "Sites     any", "any"),
        (Some(&[][..]), "Sites     none", "none"),
        (
            Some(&["a.org", "b.org"][..]),
            "Sites     only a.org, b.org",
            "a.org,b.org",
        ),
    ] {
        let mut board = with(true, allow_net);
        let page = screen(&board, 110, 70);
        assert!(page.contains(shown) && page.contains("w sites"), "{page}");
        assert!(page.contains(report::meaning("Sites").unwrap()), "{page}");
        assert!(!screen(&with(false, allow_net), 110, 70).contains("Sites"));
        assert_eq!(board.press(Char('w')), None);
        assert_eq!(board.mode, Mode::Type(Field::Sites, typed.into()));
        let dialog = screen(&board, 110, 70);
        assert!(dialog.contains("Sites of work while confined"), "{dialog}");
        assert!(dialog.contains("any, none or *.npmjs.org"), "{dialog}");
        let saved = Action::Sites(home("work"), typed.into());
        assert_eq!(board.press(Enter), Some(saved));
    }
    let mut board = with(true, None);
    for key in [Char('w'), Backspace, Backspace, Backspace] {
        board.press(key);
    }
    assert_eq!(
        board.press(Enter),
        Some(Action::Sites(home("work"), String::new()))
    );
    let mut usual = on("main");
    assert_eq!(usual.press(Char('w')), None);
    assert_eq!(usual.mode, Mode::Browse);
}

#[test]
fn servers_are_typed_and_shown_where_named_or_confined() {
    let with = |confine: bool, allow_mcp: Option<Vec<String>>| {
        let mut board = on("work");
        let config = NestConfig {
            confine,
            allow_mcp,
            ..Default::default()
        };
        let selected = board.rows.selected;
        board.rows.profiles[selected].record = Some(Record {
            agent: AgentKind::Claude,
            config,
            installed: None,
        });
        board
    };
    for (servers, shown, typed) in [
        (None, "MCP       any", "any"),
        (Some(vec![]), "MCP       none", "none"),
        (
            Some(vec!["db".into(), "git".into()]),
            "MCP       only db, git",
            "db,git",
        ),
    ] {
        let mut board = with(true, servers.clone());
        let page = screen(&board, 110, 70);
        assert!(page.contains(shown) && page.contains("m mcp"), "{page}");
        assert!(page.contains(report::meaning("MCP").unwrap()), "{page}");
        let open = screen(&with(false, servers.clone()), 110, 70);
        assert_eq!(open.contains(shown), servers.is_some(), "{open}");
        assert_eq!(board.press(Char('m')), None);
        assert_eq!(board.mode, Mode::Type(Field::Servers, typed.into()));
        let dialog = screen(&board, 110, 70);
        assert!(dialog.contains("MCP servers of work "), "{dialog}");
        let saved = Action::Servers(home("work"), typed.into());
        assert_eq!(board.press(Enter), Some(saved));
    }
    assert_eq!(on("main").press(Char('m')), None);
}

#[test]
fn a_long_value_goes_on_under_itself() {
    let mut board = on("work");
    let selected = board.rows.selected;
    let sites = ["api.example.com", "registry.example.org", "github.com"];
    board.rows.profiles[selected].record = Some(Record {
        agent: AgentKind::Claude,
        config: NestConfig {
            confine: true,
            allow_net: Some(sites.map(String::from).into()),
            ..Default::default()
        },
        installed: None,
    });
    let narrow = screen(&board, 44, 80);
    assert!(
        narrow.contains("Sites     only api.example.com,"),
        "{narrow}"
    );
    let on = "           registry.example.org,";
    assert!(narrow.contains(on), "{narrow}");
    let wide = screen(&board, 130, 70);
    let one = "Sites     only api.example.com, registry.example.org, github.com";
    assert!(wide.contains(one), "{wide}");
    let edge = screen(&board, 68, 80);
    assert!(
        edge.contains(one),
        "as wide as its place is not broken\n{edge}"
    );
    let over = screen(&board, 67, 80);
    assert!(!over.contains(one), "one sign wider is\n{over}");
}

/// A value as wide as its place is not broken, one sign wider is.
#[test]
fn a_value_is_broken_where_its_place_ends() {
    let mut board = on("work");
    let selected = board.rows.selected;
    board.rows.profiles[selected].identity.company = Some("abcdefgh ijklmnop".into());
    board.rows.profiles[selected].identity.login = Login::Held;
    let with_place = |place: u16| {
        let page = screen(&board, place + 14, 120);
        page.contains("Company   abcdefgh ijklmnop")
    };
    let first = (17..40).find(|&place| with_place(place)).unwrap();
    assert_eq!(first, 17);
    let broken = screen(&board, 16 + 14, 120);
    assert!(broken.contains("Company   abcdefgh "), "{broken}");
    assert!(broken.contains("           ijklmnop"), "{broken}");
    let foreground = |board: &Dashboard, text: &str| {
        let mut terminal = Terminal::new(TestBackend::new(100, 70)).unwrap();
        terminal.draw(|frame| board.draw(frame)).unwrap();
        let buffer = terminal.backend().buffer();
        let cells = buffer.content();
        let at = |n: usize| cells[n..n + text.len()].iter().map(|c| c.symbol());
        let found = (0..cells.len() - text.len())
            .find(|&n| at(n).eq(text.split("").skip(1).take(text.len())));
        cells[found.unwrap()].fg
    };
    let label = foreground(&board, "The version it runs");
    assert_eq!(label, board.look.paint.role(Role::Label));
    assert_ne!(foreground(&board, "abcdefgh"), label);
    board.wear(Look::new(SKINS, SKINS[0], Depth::None));
    for text in ["The version it runs", "abcdefgh"] {
        assert_eq!(foreground(&board, text), ratatui::style::Color::Reset);
    }
}

#[test]
fn what_was_typed_is_there_after_a_no() {
    for (action, field) in [
        (Action::Sites(home("work"), "a".into()), Some(Field::Sites)),
        (
            Action::Servers(home("work"), "a".into()),
            Some(Field::Servers),
        ),
        (Action::Base(home("work"), "a".into()), Some(Field::Base)),
        (Action::Rename(home("work"), "a".into()), Some(Field::Name)),
        (Action::Confine(home("work"), true), None),
    ] {
        let mut board = on("work");
        board.answer(&action, Ok("kept".into()));
        assert_eq!(board.mode, Mode::Browse);
        assert_eq!(board.message, Some(Ok("kept".into())));
        board.answer(&action, Err("it is not a site".into()));
        let mode = field.map_or(Mode::Browse, |field| Mode::Type(field, "a".into()));
        assert_eq!(board.mode, mode);
        let page = screen(&board, 80, 24);
        assert!(page.contains("✗ it is not a site"), "{page}");
        board.press(Esc);
        assert_eq!((board.mode, board.message), (Mode::Browse, None));
    }
}

#[test]
fn a_hint_is_read_whole_in_a_narrow_dialog() {
    let mut board = on("work");
    board.press(Char('w'));
    let narrow = screen(&board, 40, 24);
    for word in ["enter save", "esc cancel", "none or", "*.npmjs.org"] {
        assert!(narrow.contains(word), "{word}\n{narrow}");
    }
    let wide = screen(&board, 80, 24);
    let hint = "enter save   esc cancel   any, none or *.npmjs.org,…";
    let rows: Vec<_> = wide.lines().collect();
    let hint = rows.iter().position(|row| row.contains(hint)).unwrap();
    assert!(rows[hint - 2].contains("any▏"), "{wide}");
}

#[test]
fn the_ides_are_offered_only_while_one_is_not_set_up() {
    let mut board = on("work");
    assert_eq!(board.press(Char('i')), None);
    assert!(!screen(&board, 130, 30).contains(" i set up"));
    board.seen.ides = vec!["VS Code".into(), "Cursor".into()];
    let text = screen(&board, 130, 30);
    assert!(text.contains(" i set up VS Code, Cursor"), "{text}");
    assert_eq!(board.press(Char('i')), Some(Action::Ide));
    board.rows.profiles.clear();
    assert_eq!(
        board.press(Char('i')),
        Some(Action::Ide),
        "whoever is there"
    );
}

#[test]
fn a_question_that_takes_two_lines_still_shows_its_answers() {
    for question in [Question::SignOut, Question::Ungroup("api".into())] {
        let mut board = on("work");
        board.mode = Mode::Confirm(question.clone());
        let text = screen(&board, 40, 16);
        assert!(text.contains("any other key"), "{question:?}\n{text}");
    }
}

/// The only way out is `q`: Esc closes what is open, Control means nothing.
#[test]
fn only_q_leaves() {
    use ratatui::crossterm::event::{KeyEvent, KeyModifiers};
    let plain = |code| KeyEvent::new(code, KeyModifiers::NONE);
    let held = |code| KeyEvent::new(code, KeyModifiers::CONTROL);
    assert_eq!(on("work").hear(plain(Char('q'))), Some(Action::Quit));
    assert_eq!(on("work").hear(plain(Esc)), None);
    for key in [Char('c'), Char('q'), Esc] {
        assert_eq!(on("work").hear(held(key)), None);
    }
    let mut board = on("work");
    board.press(Char('n'));
    for _ in 0..2 {
        assert_eq!(board.press(Esc), None);
        assert_eq!(board.mode, Mode::Browse);
    }
    assert_eq!(board.rows.profiles[board.rows.selected].name, "work");
    board.press(Char('n'));
    for key in [plain(Char('a')), held(Char('c')), plain(Char('q'))] {
        assert_eq!(board.hear(key), None);
    }
    assert_eq!(board.mode, Mode::Type(Field::NewProfile, "aq".into()));
}

/// What the details say under their `codeglance` heading, the first line
/// after the empty one that sets the heading apart.
fn glance_state(shown: &str) -> String {
    let details: Vec<String> = shown
        .lines()
        .map(|line| line.chars().skip(30).collect::<String>().trim().to_owned())
        .collect();
    let at = details
        .iter()
        .position(|line| line.starts_with("CODEGLANCE ─"));
    let at = at.unwrap_or_else(|| panic!("no codeglance heading\n{shown}"));
    assert_eq!(
        details[at + 1],
        "",
        "an empty line under the heading\n{shown}"
    );
    details[at + 2].clone()
}

/// The line a key stands on, as the screen shows it.
fn line_of<'a>(shown: &'a str, pair: &str) -> &'a str {
    shown
        .lines()
        .find(|line| line.contains(pair))
        .unwrap_or_else(|| panic!("{pair}\n{shown}"))
}

#[test]
fn the_header_names_the_version_that_runs() {
    for width in [44, 100] {
        let shown = screen(&board(), width, 30);
        let header = format!("envai {}", env!("CARGO_PKG_VERSION"));
        assert!(line_of(&shown, "envai").contains(&header), "{shown}");
    }
}

/// The profile's keys at the left and envai's at the right of one line,
/// the less common ones in a muted row of their own under it.
#[test]
fn the_keys_stand_in_two_groups_and_a_row_of_the_rest() {
    let shown = screen(&on("work"), 200, 30);
    let does = line_of(&shown, "enter open");
    assert!(does.starts_with(" enter open"), "{shown}");
    assert!(!does.contains("b base"), "{shown}");
    let (left, right) = does.split_once("a codeglance").unwrap();
    assert!(
        right.contains("n new") && right.trim_end().ends_with("q quit"),
        "{shown}"
    );
    assert!(right.starts_with("  "), "a gap between the groups\n{shown}");
    assert!(left.contains("o own login"), "{shown}");
    let also = line_of(&shown, "b base");
    assert!(also.starts_with(" also  "), "{shown}");
    assert!(
        also.contains("m mcp") && also.contains("d doctor"),
        "{shown}"
    );
    let short = screen(&on("work"), 200, 20);
    assert!(
        !short.contains("b base") || short.lines().filter(|l| l.contains("also")).count() == 1,
        "a short screen keeps the row of the rest to one line\n{short}"
    );
}

#[test]
fn a_long_profile_name_is_in_the_header_and_the_keys_stay() {
    let mut board = on("work");
    let selected = board.rows.selected;
    board.rows.profiles[selected].name = "a-very-long-profile-name".into();
    let shown = screen(&board, 120, 30);
    assert!(
        line_of(&shown, "uses").contains("uses a-very-long-profile-name"),
        "{shown}"
    );
    assert!(
        line_of(&shown, "enter open").starts_with(" enter open"),
        "{shown}"
    );
}

#[test]
fn the_usual_profile_has_one_line_of_keys() {
    let shown = screen(&on("main"), 130, 30);
    let does = line_of(&shown, "enter open");
    assert!(
        does.starts_with(" enter open") && does.contains("q quit"),
        "{shown}"
    );
    assert!(
        !shown.contains("b base"),
        "the keys of a setup it does not have\n{shown}"
    );
}

/// Three days and a little: what Claude itself warns of.
fn ending_board(name: &str, left: std::time::Duration) -> Dashboard {
    let mut board = on(name);
    board.seen.learn(home(name), Some(board.seen.now + left));
    board
}

const DAYS: u64 = 24 * 60 * 60;

#[test]
fn a_login_that_ends_soon_is_marked_in_the_list_and_explained_in_the_details() {
    let soon = std::time::Duration::from_secs(3 * DAYS + 60);
    let board = ending_board("work", soon);
    let page = screen(&board, 140, 40);
    assert!(page.contains("Claude Team  login ends"), "{page}");
    assert!(page.contains("login ends in 3\u{a0}d"), "{page}");
    assert!(page.contains("/login in Claude renews it"), "{page}");
    let mut elsewhere = board;
    elsewhere.rows.selected = 0;
    let page = screen(&elsewhere, 140, 40);
    assert!(
        page.contains("Claude Team  login ends"),
        "the list warns whoever is chosen\n{page}"
    );
    assert!(!page.contains("login ends in"), "{page}");
}

#[test]
fn a_login_that_ends_later_is_only_told_in_the_details() {
    let later = std::time::Duration::from_secs(20 * DAYS + 60);
    let page = screen(&ending_board("work", later), 140, 40);
    assert!(page.contains("login for 20\u{a0}d"), "{page}");
    assert!(
        !page.contains("login ends") && !page.contains("renews it"),
        "{page}"
    );
}

#[test]
fn a_login_that_ended_says_so() {
    let mut board = on("work");
    board.seen.learn(
        home("work"),
        Some(board.seen.now - std::time::Duration::from_secs(60)),
    );
    let page = screen(&board, 140, 40);
    assert!(page.contains("Claude Team  login ended"), "{page}");
    assert!(
        page.contains("work  Claude Team  work@example.com  login ended")
            && page.contains("renews it"),
        "{page}"
    );
}

#[test]
fn only_a_login_that_is_there_ends_and_a_silent_claude_forgets_it() {
    let soon = std::time::Duration::from_secs(DAYS);
    let mut board = ending_board("new", soon);
    let page = screen(&board, 140, 40);
    assert!(!page.contains("login end"), "{page}");
    board.seen.learn(home("work"), Some(board.seen.now + soon));
    board.rows.selected = 1;
    assert!(screen(&board, 140, 40).contains("login ends in"));
    board.seen.learn(home("work"), None);
    let page = screen(&board, 140, 40);
    assert!(
        !page.contains("login for") && !page.contains("login end"),
        "{page}"
    );
    assert!(
        board.seen.login_ends.contains_key(&home("new")),
        "the others are kept"
    );
}

#[test]
fn a_session_older_than_its_profile_s_claude_is_offered_a_restart() {
    let mut board = on("work");
    let session = |id: &str, restarts: Option<&str>| envai::core::sessions::Session {
        id: id.into(),
        folder: root("shop"),
        since: 0,
        status: Some("busy".into()),
        from: None,
        version: Some("2.1.333".parse().unwrap()),
        restarts_into: restarts.map(|v| v.parse().unwrap()),
    };
    board.seen.live = Live::from([(
        home("work"),
        vec![session("a", Some("2.1.335")), session("b", None)],
    )]);
    let page = screen(&board, 140, 40);
    assert_eq!(
        page.matches("runs 2.1.333, restart for 2.1.335").count(),
        1,
        "{page}"
    );
    let at = |what: &str| page.find(what).unwrap_or_else(|| panic!("{what}\n{page}"));
    assert!(
        at("SESSIONS") < at("restart for") && at("restart for") < at("WHERE IT APPLIES"),
        "{page}"
    );
}

/// Codex is started and signed in and out; the rest is kept for Claude.
#[test]
fn a_codex_profile_has_its_login_and_nothing_of_claude_s() {
    let codex = |name: &str| {
        let mut board = on(name);
        let selected = board.rows.selected;
        board.rows.profiles[selected].agent = AgentKind::Codex;
        board
    };
    let mut quiet = codex("work");
    let selected = quiet.rows.selected;
    quiet.rows.profiles[selected].identity.plan = None;
    let shown = screen(&quiet, 200, 30);
    let row = line_of(&shown, "○ work");
    let title = line_of(&shown, "work  Codex");
    assert!(
        title.contains("Codex"),
        "its title says whose it is\n{shown}"
    );
    let _ = row;
    let shown = screen(&codex("new"), 200, 30);
    let also = line_of(&shown, "l sign in");
    assert!(
        also.contains("also") || shown.contains("x remove"),
        "{shown}"
    );
    assert!(
        shown.contains("a codeglance"),
        "every agent can have it\n{shown}"
    );
    assert!(shown.contains("h history"));
    for claude_only in ["v update", "d doctor", "b base"] {
        assert!(!shown.contains(claude_only), "{claude_only}\n{shown}");
    }
    for key in "vdcfgbwm".chars() {
        let mut board = codex("new");
        assert_eq!(board.press(Char(key)), None, "{key}");
        assert!(
            board.mode == Mode::Browse && board.message.is_none(),
            "{key}"
        );
    }
    assert_eq!(
        codex("new").press(Char('l')),
        Some(Action::SignIn(home("new")))
    );
    let mut signed = codex("work");
    assert_eq!(signed.press(Char('l')), None);
    assert_eq!(signed.mode, Mode::Confirm(Question::SignOut));
    let mut made = codex("new");
    made.press(Char('x'));
    assert_eq!(made.mode, Mode::Confirm(Question::Remove));
    let mut found = codex("work");
    found.press(Char('x'));
    assert_eq!(found.mode, Mode::Confirm(Question::Remove));
    let mut usual = codex("main");
    assert_eq!(
        usual.press(Char('x')),
        None,
        "the usual one is never removed"
    );
    assert_eq!(usual.mode, Mode::Browse);
    assert_eq!(
        usual.press(Char('l')),
        None,
        "the usual one is left as it is"
    );
    assert_eq!(usual.mode, Mode::Browse);
    assert_eq!(
        on("new").press(Char('v')),
        Some(Action::Update(home("new")))
    );
    let mut claude = on("work");
    claude.press(Char('h'));
    assert!(
        claude.mode != Mode::Browse || claude.message.is_some(),
        "Claude still has its history"
    );
    let shown = screen(&on("new"), 200, 30);
    assert!(shown.contains("h history") && shown.contains("d doctor"));
}

/// Each agent's profile that starts here is named, and its details say what
/// envai does with it.
#[test]
fn the_header_names_what_every_agent_starts_here() {
    let mut board = on("new");
    let selected = board.rows.selected;
    board.rows.profiles[selected].agent = AgentKind::Codex;
    board
        .rows
        .here
        .starts
        .push(starts("new", Reason::Told(root("shop"))));
    let shown = screen(&board, 140, 30);
    let header = line_of(&shown, "envai");
    assert!(header.contains("~/work/shop uses work and new"), "{shown}");
    assert!(
        shown.contains("Your own Codex, started on this profile"),
        "{shown}"
    );
    assert!(
        !shown.contains("Base") && !shown.contains("Parents"),
        "{shown}"
    );
    let mut usual = on("main");
    let selected = usual.rows.selected;
    usual.rows.profiles[selected].agent = AgentKind::Codex;
    let shown = screen(&usual, 140, 30);
    assert!(
        shown.contains("Your usual Codex. envai leaves it as it is."),
        "{shown}"
    );
    let shown = screen(&on("main"), 140, 30);
    assert!(shown.contains("Your usual Claude."), "{shown}");
    let elsewhere = Here {
        dir: root("x"),
        starts: vec![
            starts("gone", Reason::Default),
            starts("new", Reason::Default),
        ],
    };
    let first = Dashboard::new(profiles(), elsewhere, Path::new(HOME));
    assert_eq!(
        first.rows.profiles[first.rows.selected].name, "new",
        "the one that starts here"
    );
    let mut nobody = on("work");
    nobody.rows.here.starts.clear();
    let header = line_of(&screen(&nobody, 140, 30), "envai").to_owned();
    assert!(!header.contains("uses"), "{header}");
}

#[test]
fn codeglance_is_offered_with_what_it_is_until_it_is_installed() {
    for (key, asked) in [(Char('a'), Some(home("work"))), (Char('t'), None)] {
        let mut board = on("work");
        assert_eq!(board.press(key), None);
        assert_eq!(board.mode, Mode::Offer(Offer::Codeglance(asked.clone())));
        let shown = screen(&board, 100, 24);
        assert!(shown.contains("Install codeglance?"), "{shown}");
        assert!(shown.contains("a map of the code"), "{shown}");
        assert!(
            shown.contains("cargo install --locked codeglance"),
            "{shown}"
        );
        assert!(shown.contains("y install"), "{shown}");
        let mut brewed = on("work");
        brewed.seen.codeglance.install = brewed_getting("install");
        brewed.press(key);
        let shown = screen(&brewed, 100, 24);
        assert!(
            shown.contains("It runs: brew install rubilax84/tap/codeglance"),
            "{shown}"
        );
        let mut cancelled = on("work");
        cancelled.press(key);
        assert_eq!(cancelled.press(Enter), None);
        assert_eq!(cancelled.mode, Mode::Browse);
        assert_eq!(
            board.press(Char('y')),
            Some(Action::InstallCodeglance(asked))
        );
        assert_eq!(board.mode, Mode::Browse);
    }
    for (width, height) in [(80, 24), (60, 36), (44, 40)] {
        let mut board = on("work");
        board.press(Char('t'));
        let shown = screen(&board, width, height);
        for part in [
            "Install codeglance?",
            "other.",
            "It runs: cargo",
            "y install",
        ] {
            assert!(shown.contains(part), "{part} at {width}x{height}\n{shown}");
        }
    }
    let mut empty = Dashboard::new(Vec::new(), here(), Path::new(HOME));
    empty.press(Char('t'));
    assert_eq!(
        empty.press(Char('y')),
        Some(Action::InstallCodeglance(None))
    );
}

#[test]
fn once_installed_a_switches_it_and_t_opens_the_board() {
    let installed = |name: &str, on_for: &[&str]| {
        let mut board = on(name);
        board.seen.codeglance = Glance {
            installed: true,
            on: on_for.iter().map(|name| home(name)).collect(),
            ..Glance::default()
        };
        board
    };
    for name in ["main", "work", "lab"] {
        let pressed = installed(name, &[]).press(Char('a'));
        assert_eq!(pressed, Some(Action::Codeglance(home(name), true)));
        let pressed = installed(name, &[name]).press(Char('a'));
        assert_eq!(pressed, Some(Action::Codeglance(home(name), false)));
    }
    let mut board = installed("work", &[]);
    assert_eq!(board.board_due(false), None, "no board open");
    assert_eq!(board.press(Char('t')), None);
    assert_eq!(board.mode, Mode::Board(Board::of(root("shop"))));
    assert_eq!(board.board_due(false), Some(root("shop")), "read at once");
    assert!(screen(&board, 100, 24).contains("Reading the board…"));
    board.show_board(&root("blog"), Ok("another folder's".into()));
    assert!(screen(&board, 100, 24).contains("Reading the board…"));
    board.show_board(
        &root("shop"),
        Ok(
            "At the board now: codex 5 (2 min).\nClaimed:\n- src/a.rs · codex 5 · 9 min left"
                .into(),
        ),
    );
    assert_eq!(board.board_due(false), None);
    assert_eq!(board.board_due(true), Some(root("shop")), "and again later");
    let shown = screen(&board, 100, 24);
    assert!(shown.contains("Board of ~/work/shop"), "{shown}");
    assert!(
        shown.contains("- src/a.rs · codex 5 · 9 min left"),
        "{shown}"
    );
    assert!(shown.contains("esc close"), "{shown}");
    let narrow = screen(&board, 44, 40);
    assert!(
        narrow.contains("9 min left") && narrow.contains("Claimed:"),
        "{narrow}"
    );
    board.show_board(
        &root("shop"),
        Err("No board here: not in a repository".into()),
    );
    assert!(screen(&board, 100, 24).contains("No board here: not in a repository"));
    for key in [Char('q'), Enter, Char('a'), Down] {
        assert_eq!(board.press(key), None, "{key:?}");
        assert!(matches!(board.mode, Mode::Board(_)), "{key:?}");
    }
    assert_eq!(board.press(Esc), None);
    assert_eq!(board.mode, Mode::Browse);
    let mut browsing = installed("work", &[]);
    browsing.show_board(&root("shop"), Ok("lost".into()));
    assert_eq!(browsing.mode, Mode::Browse, "a late answer opens nothing");
}

#[test]
fn every_profile_says_whether_its_agent_has_codeglance() {
    let mut board = on("main");
    let shown = screen(&board, 120, 40);
    assert!(
        line_of(&shown, "enter open").contains("a codeglance"),
        "on the usual profile's one line: {shown}"
    );
    assert_eq!(glance_state(&shown), "not installed", "{shown}");
    board.seen.codeglance = Glance {
        installed: true,
        on: [home("main")].into(),
        ..Glance::default()
    };
    let shown = screen(&board, 120, 40);
    assert_eq!(glance_state(&shown), "on", "{shown}");
    assert!(!shown.contains("waits for your OK"), "{shown}");
    board.seen.codeglance.waiting = [home("main")].into();
    let shown = screen(&board, 120, 40);
    assert!(
        shown.contains("Codex waits for your OK: type /hooks in Codex"),
        "the one whose Codex waits is told how to finish: {shown}"
    );
    board.rows.selected = 1;
    let shown = screen(&board, 120, 40);
    assert!(
        !shown.contains("waits for your OK"),
        "only that one: {shown}"
    );
    board.seen.codeglance.waiting.clear();
    assert_eq!(glance_state(&shown), "off", "{shown}");
    assert!(shown.contains("t board"), "{shown}");
    assert!(
        line_of(&shown, "enter open").contains("a codeglance"),
        "every profile's own line has it: {shown}"
    );
}

#[test]
fn an_agent_this_mac_lacks_is_offered_where_a_key_would_start_it() {
    let lacking = |name: &str, agent: AgentKind| {
        let mut board = on(name);
        let selected = board.rows.selected;
        board.rows.profiles[selected].agent = agent;
        board.seen.missing = [agent].into();
        board
    };
    for key in [Enter, Char('l'), Char('a')] {
        let mut board = lacking("work", AgentKind::Antigravity);
        assert_eq!(board.press(key), None, "{key:?}");
        assert_eq!(
            board.mode,
            Mode::Offer(Offer::Agent(AgentKind::Antigravity))
        );
        let shown = screen(&board, 100, 24);
        for part in [
            "Install Antigravity?",
            format!("not installed on {THIS_COMPUTER}").as_str(),
            "It runs: curl -fsSL https://antigravity.google/cli/install.sh | bash",
            "y install",
        ] {
            assert!(shown.contains(part), "{part}\n{shown}");
        }
        assert_eq!(
            board.press(Char('y')),
            Some(Action::InstallAgent(AgentKind::Antigravity))
        );
        let mut cancelled = lacking("work", AgentKind::Antigravity);
        cancelled.press(key);
        assert_eq!(cancelled.press(Esc), None);
        assert_eq!(cancelled.mode, Mode::Browse);
    }
    let mut renamed = lacking("work", AgentKind::Codex);
    renamed.press(Char('r'));
    assert!(
        matches!(renamed.mode, Mode::Type(Field::Name, _)),
        "what needs no agent still works"
    );
    let mut usual = lacking("main", AgentKind::Claude);
    usual.press(Enter);
    assert_eq!(usual.mode, Mode::Offer(Offer::Agent(AgentKind::Claude)));
    let shown = screen(&usual, 100, 24);
    assert!(
        shown.contains("npm install -g @anthropic-ai/claude-code"),
        "{shown}"
    );
    let mut managed = lacking("work", AgentKind::Claude);
    assert_eq!(
        managed.press(Enter),
        Some(Action::Open(home("work"))),
        "envai brings the Claude of its own profiles"
    );
    for name in ["work", "main"] {
        let mut there = on(name);
        there.seen.missing = [AgentKind::Antigravity].into();
        let opened = there.press(Enter);
        assert_eq!(
            opened,
            Some(Action::Open(home(name))),
            "another agent lacks"
        );
    }
}

/// The board as envai shows it, every agent offered: a Claude-only Mac on
/// which Codex is installed and Antigravity is not.
fn offering() -> Dashboard {
    let mut board = board();
    board.rows.offered = AgentKind::ALL.to_vec();
    board.seen.missing = [AgentKind::Antigravity].into();
    board
}

fn absent_row(board: &mut Dashboard, kind: AgentKind) {
    let at = match kind {
        AgentKind::Codex => 0,
        _ => 1,
    };
    board.rows.selected = board.rows.profiles.len() + at;
}

#[test]
fn an_agent_with_no_profile_is_listed_under_the_profiles() {
    let offered = offering();
    let shown = screen(&offered, 110, 22);
    let codex = line_of(&shown, "○ Codex");
    let antigravity = line_of(&shown, "○ Antigravity");
    let lab = line_of(&shown, "○ lab");
    let row = |line: &str| shown.lines().position(|l| l == line).unwrap();
    assert!(
        row(lab) < row(codex) && row(codex) < row(antigravity),
        "{shown}"
    );
    for part in ["installed, never started", "not installed"] {
        assert!(shown.contains(part), "{part}\n{shown}");
    }
    assert!(
        !shown.contains("○ Claude"),
        "envai brings Claude itself: {shown}"
    );
    let mut plain = board();
    plain.seen.missing = [AgentKind::Antigravity].into();
    assert!(
        !screen(&plain, 110, 22).contains("Antigravity"),
        "nothing offered"
    );
    let mut claudeless = offering();
    for profile in &mut claudeless.rows.profiles {
        profile.agent = AgentKind::Codex;
    }
    let shown = screen(&claudeless, 110, 22);
    assert!(
        !shown.contains("○ Claude"),
        "not even with no Claude: {shown}"
    );
    assert!(shown.contains("○ Antigravity"), "{shown}");
    let mut listed = offering();
    listed.rows.profiles[2].agent = AgentKind::Codex;
    let shown = screen(&listed, 110, 22);
    assert!(!shown.contains("○ Codex"), "Codex has a profile: {shown}");
    assert!(shown.contains("○ Antigravity"), "{shown}");
}

#[test]
fn enter_on_an_agent_this_mac_lacks_offers_its_installer() {
    let mut board = offering();
    absent_row(&mut board, AgentKind::Antigravity);
    let shown = screen(&board, 110, 22);
    for part in [
        format!("Antigravity is not installed on {THIS_COMPUTER}").as_str(),
        "enter install",
    ] {
        assert!(shown.contains(part), "{part}\n{shown}");
    }
    assert_eq!(board.press(Enter), None);
    assert_eq!(
        board.mode,
        Mode::Offer(Offer::Agent(AgentKind::Antigravity))
    );
    assert_eq!(
        board.press(Char('y')),
        Some(Action::InstallAgent(AgentKind::Antigravity))
    );
}

#[test]
fn enter_on_an_agent_never_started_starts_it_where_the_person_is() {
    let mut board = offering();
    absent_row(&mut board, AgentKind::Codex);
    let shown = screen(&board, 110, 22);
    for part in [
        "Codex is installed but was never started",
        "Enter starts codex in ~/work/shop",
        "enter start",
    ] {
        assert!(shown.contains(part), "{part}\n{shown}");
    }
    assert_eq!(
        board.press(Enter),
        Some(Action::FirstStart(AgentKind::Codex))
    );
    assert_eq!(board.mode, Mode::Browse);
}

#[test]
fn an_absent_agent_has_no_profile_to_act_on() {
    for key in [
        Char('r'),
        Char('x'),
        Char('u'),
        Char('l'),
        Char('a'),
        Char('s'),
        Char('d'),
    ] {
        let mut board = offering();
        absent_row(&mut board, AgentKind::Codex);
        assert_eq!(board.press(key), None, "{key:?}");
        assert_eq!(board.mode, Mode::Browse, "{key:?}");
    }
    let mut board = offering();
    absent_row(&mut board, AgentKind::Codex);
    assert_eq!(
        board.press(Char('q')),
        Some(Action::Quit),
        "envai's keys still work"
    );
    board.press(Char('n'));
    assert!(matches!(board.mode, Mode::Type(Field::NewProfile, _)));
}

#[test]
fn the_selection_walks_into_the_absent_agents_and_stops_at_the_last() {
    let mut offered = offering();
    for _ in 0..10 {
        offered.press(Char('j'));
    }
    assert_eq!(offered.rows.selected, offered.rows.profiles.len() + 1);
    let mut plain = board();
    for _ in 0..10 {
        plain.press(Char('j'));
    }
    assert_eq!(
        plain.rows.selected,
        plain.rows.profiles.len() - 1,
        "nothing offered"
    );
}

#[test]
fn after_its_first_start_an_agent_is_selected_on_its_new_profile() {
    let mut board = offering();
    absent_row(&mut board, AgentKind::Codex);
    let mut list = profiles();
    let mut codex = profile("codex", Kind::Usual, true);
    codex.agent = AgentKind::Codex;
    list.insert(0, codex);
    board.rows.reload(list, here());
    assert_eq!(board.rows.profiles[board.rows.selected].name, "codex");
    let mut still = offering();
    absent_row(&mut still, AgentKind::Antigravity);
    let fewer = profiles()[..2].to_vec();
    still.rows.reload(fewer, here());
    assert_eq!(
        still.rows.selected, 3,
        "still absent: its row, wherever it moved"
    );
    let mut more = profiles();
    more.extend([
        profile("x", Kind::Made, true),
        profile("y", Kind::Made, true),
    ]);
    still.rows.reload(more, here());
    assert_eq!(still.rows.selected, 7, "and after more profiles too");
    let mut gone = offering();
    absent_row(&mut gone, AgentKind::Antigravity);
    gone.rows.offered = Vec::new();
    gone.rows.reload(profiles(), here());
    assert_eq!(
        gone.rows.selected,
        gone.rows.profiles.len() - 1,
        "no row left: the last one"
    );
}

/// How a Mac with Homebrew installs codeglance (`install`) or brings it up
/// to date (`upgrade`), as the loop learns it.
fn brewed_getting(how: &str) -> envai::core::programs::Getting {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap().keep();
    let brew = dir.join("tools/brew");
    let program = dir.join("Cellar/codeglance/1/bin/codeglance");
    for file in [&brew, &program] {
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, "#!/bin/sh\n").unwrap();
        std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    match how {
        "install" => envai::core::codeglance::getting(Some(dir.join("tools").into())),
        _ => envai::core::codeglance::upgrading(Some(&program), None),
    }
}

/// codeglance installed at `installed`, `newest` the newest out.
fn glancing(installed: Option<&str>, newest: Option<&str>) -> Dashboard {
    let mut board = on("work");
    board.seen.codeglance = Glance {
        installed: true,
        version: installed.map(|v| v.parse().unwrap()),
        on: [home("main")].into(),
        ..Glance::default()
    };
    board.seen.codeglance_newest = newest.map(|v| v.parse().unwrap());
    board
}

#[test]
fn a_newer_codeglance_is_offered_under_p_and_installed_on_a_yes() {
    for width in [120, 60] {
        let shown = screen(&glancing(Some("0.2.5"), Some("0.2.6")), width, 30);
        let envai = line_of(&shown, "p upgrade codeglance");
        assert!(
            !envai.contains("enter open"),
            "with the rest of the keys, not with the profile's own: {shown}"
        );
    }
    let mut board = glancing(Some("0.2.5"), Some("0.2.6"));
    assert_eq!(board.press(Char('p')), None);
    assert_eq!(
        board.mode,
        Mode::Offer(Offer::Upgrade {
            from: "0.2.5".parse().unwrap(),
            to: "0.2.6".parse().unwrap()
        })
    );
    let shown = screen(&board, 100, 30);
    for part in [
        "Upgrade codeglance?",
        format!("codeglance 0.2.6 is out; {THIS_COMPUTER} has 0.2.5.").as_str(),
        "It runs: cargo install --locked codeglance",
        "y install",
    ] {
        assert!(shown.contains(part), "{part}\n{shown}");
    }
    assert_eq!(board.press(Char('y')), Some(Action::UpgradeCodeglance));
    assert_eq!(board.mode, Mode::Browse);
    let mut brewed = glancing(Some("0.2.5"), Some("0.2.6"));
    brewed.seen.codeglance.upgrade = brewed_getting("upgrade");
    brewed.press(Char('p'));
    let shown = screen(&brewed, 100, 30);
    assert!(
        shown.contains("It runs: brew upgrade rubilax84/tap/codeglance"),
        "the way this Mac installed it: {shown}"
    );
    let mut cancelled = glancing(Some("0.2.5"), Some("0.2.6"));
    cancelled.press(Char('p'));
    assert_eq!(cancelled.press(Char('n')), None);
    assert_eq!(cancelled.mode, Mode::Browse);
}

#[test]
fn no_codeglance_upgrade_is_offered_unless_one_newer_than_the_installed_is_out() {
    for (installed, newest) in [
        (Some("0.2.6"), Some("0.2.6")),
        (Some("0.2.7"), Some("0.2.6")),
        (Some("0.2.6"), None),
        (None, Some("0.2.6")),
        (None, None),
    ] {
        let mut board = glancing(installed, newest);
        let shown = screen(&board, 120, 30);
        assert!(
            !shown.contains("upgrade codeglance"),
            "{installed:?} {newest:?}\n{shown}"
        );
        assert_eq!(board.press(Char('p')), None);
        assert_eq!(board.mode, Mode::Browse, "{installed:?} {newest:?}");
        assert_eq!(board.message, None);
    }
}

#[test]
fn a_claude_profiles_week_with_codeglance_is_said_in_its_details() {
    let week = |lookups, whole_file_reads| Week {
        lookups,
        whole_file_reads,
    };
    let mut board = glancing(Some("0.2.6"), None);
    board.rows.selected = 0;
    board.seen.count(home("main"), Some(week(370, 48)));
    let shown = screen(&board, 120, 40);
    assert!(
        shown.contains("This week: 370 lookups, 48 files read whole"),
        "{shown}"
    );
    let week_line = line_of(&shown, "This week");
    assert!(
        week_line.contains("This week") && glance_state(&shown) == "on",
        "under the state, said once: {shown}"
    );
    board.seen.count(home("main"), Some(week(1, 1)));
    let shown = screen(&board, 120, 40);
    assert!(
        shown.contains("This week: 1 lookup, 1 file read whole"),
        "{shown}"
    );
    board.seen.count(home("main"), None);
    assert!(
        !screen(&board, 120, 40).contains("This week"),
        "no longer counted"
    );
    board.seen.count(home("main"), Some(week(370, 48)));
    board.seen.codeglance.on.clear();
    let shown = screen(&board, 120, 40);
    assert!(
        glance_state(&shown) == "off" && !shown.contains("This week"),
        "turned off since: {shown}"
    );
    let mut other = glancing(Some("0.2.6"), None);
    other.seen.count(home("main"), Some(week(370, 48)));
    assert!(
        !screen(&other, 120, 40).contains("This week"),
        "another profile's"
    );
}

fn measured() -> envai::core::limits::Limits {
    use envai::core::limits::{Limits, Window};
    Limits {
        five_hours: Window::default(),
        week: Window {
            used: 12_000,
            resets: None,
            reached: false,
            ..Default::default()
        },
    }
}

#[test]
fn a_claude_profile_with_windows_says_them_in_the_list_and_on_the_board() {
    let limits = [(home("work"), measured())].into();
    let text = plain(&listing::list(
        &profiles(),
        &[],
        &Live::new(),
        &limits,
        Path::new(HOME),
        usize::MAX,
    ));
    let said = "5 h: no message in it · week 12k tokens, reset not known";
    let (work, rest) = text.split_once(said).expect(&text);
    assert!(
        work.trim_end().ends_with("╰ ~/work/shop") && rest.starts_with(" (tokens counted"),
        "{text}"
    );
    assert_eq!(
        text.matches(said).count(),
        1,
        "only the profile that has them"
    );

    let mut board = on("work");
    board.seen.measure(home("work"), Some(measured()));
    let page = screen(&board, 160, 40);
    assert!(page.contains("no message in it"), "{page}");
    assert!(page.contains("12k tokens · reset unknown"), "{page}");
    board.seen.measure(home("work"), None);
    let page = screen(&board, 160, 40);
    assert!(
        !page.contains("no message in it") && page.contains("no limit data for this agent"),
        "forgotten when it has none\n{page}"
    );
}
