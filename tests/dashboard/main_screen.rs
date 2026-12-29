//! The main screen, layout A, drawn into a buffer at the widths and heights
//! a terminal has, with four profiles and sessions that look alike.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use envai::core::agent::AgentKind;
use envai::core::codeglance::week::Week;
use envai::core::identity::{Identity, Login};
use envai::core::limits::{Limits, Window};
use envai::core::profile::{Kind, Link, Profile};
use envai::core::registry::Record;
use envai::core::sessions::Session;
use envai::core::talks::Talk;
use envai::ui::dashboard::{Dashboard, Depth, Glance, Here, Look, Role, SKINS};
use envai::ui::listing::{Reason, Starts};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::buffer::Buffer;
use ratatui::crossterm::event::KeyCode;

const HOME: &str = "/Users/x";
const NOW: u64 = 1_800_000_000;
const HOUR: u64 = 3600;
const SHOP: &str = "/Users/x/work/shop";
/// Where `ENVAI_SCREEN_DIR` says the renders are kept for a person to read.
const DUMP: &str = "ENVAI_SCREEN_DIR";

fn now() -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_secs(NOW)
}

fn home(name: &str) -> PathBuf {
    Path::new(HOME).join(format!(".{name}"))
}

fn profile(name: &str, agent: AgentKind, plan: Option<&str>, login: Login) -> Profile {
    Profile {
        agent,
        name: name.into(),
        kind: if name == "main" {
            Kind::Usual
        } else {
            Kind::Found
        },
        home: home(name),
        identity: Identity {
            login,
            email: Some(format!("{name}@example.com")),
            plan: plan.map(str::to_owned),
            company: None,
        },
        record: Some(Record::default()),
        folders: Default::default(),
        is_default: name == "main",
    }
}

fn window(used: u64, cap: u64, resets_in: Option<u64>) -> Window {
    Window {
        used,
        cap: Some(cap),
        resets: resets_in.map(|secs| (NOW + secs) as i64),
        reached: false,
        reported: None,
    }
}

fn limits(five: u8, week: u8) -> Limits {
    Limits {
        five_hours: window(u64::from(five) * 10_000, 1_000_000, Some(2 * HOUR + 600)),
        week: window(u64::from(week) * 100_000, 10_000_000, None),
        observed: None,
    }
}

fn session(id: &str, folder: &str, ago: u64, from: Option<&'static str>) -> Session {
    Session {
        id: id.into(),
        folder: PathBuf::from(folder),
        since: (NOW - ago) * 1000,
        status: None,
        from,
        version: None,
        restarts_into: None,
    }
}

fn talk(id: &str, title: &str, folder: &str, ago: u64) -> Talk {
    Talk {
        id: id.into(),
        folder: PathBuf::from(folder),
        title: title.into(),
        when: now() - Duration::from_secs(ago),
    }
}

/// Four profiles; `work` starts here, has three sessions in one folder, and
/// is the one this envai was started from.
fn board() -> Dashboard {
    let mut work = profile("claude-work", AgentKind::Claude, Some("Team"), Login::Held);
    work.name = "work".into();
    work.folders = [(PathBuf::from(SHOP), Link::Told)].into();
    let mut main = profile("claude", AgentKind::Claude, Some("Max 5x"), Login::Held);
    main.name = "main".into();
    main.kind = Kind::Usual;
    main.is_default = true;
    let codex = profile("codex", AgentKind::Codex, None, Login::Held);
    let antigravity = profile("antigravity", AgentKind::Antigravity, None, Login::Held);
    let here = Here {
        dir: PathBuf::from(SHOP),
        starts: vec![Starts {
            profile: work.home.clone(),
            reason: Reason::Told(PathBuf::from(SHOP)),
        }],
    };
    let mut board = Dashboard::new(
        vec![main.clone(), work.clone(), codex, antigravity],
        here,
        Path::new(HOME),
    );
    let seen = &mut board.seen;
    seen.now = now();
    seen.this_session = Some("w2".into());
    seen.learn(
        work.home.clone(),
        Some(now() + Duration::from_secs(18 * 24 * HOUR + 12 * HOUR)),
    );
    seen.measure(main.home.clone(), Some(limits(65, 20)));
    seen.measure(work.home.clone(), Some(limits(30, 90)));
    seen.codeglance = Glance {
        installed: true,
        on: [work.home.clone(), main.home.clone()].into(),
        ..Glance::default()
    };
    seen.count(
        work.home.clone(),
        Some(Week {
            lookups: 412,
            whole_file_reads: 9,
        }),
    );
    seen.live.insert(
        work.home.clone(),
        vec![
            session("w1", SHOP, 4 * HOUR, None),
            session("w2", SHOP, 20 * 60, None),
            session("w3", SHOP, 90, Some("VS Code")),
        ],
    );
    seen.live.insert(
        main.home.clone(),
        vec![session("m1", "/Users/x/work/api", 2 * HOUR, None)],
    );
    seen.live.insert(
        home("codex"),
        vec![session("", "/Users/x/work/api", 600, None)],
    );
    seen.remember(
        work.home.clone(),
        vec![
            talk("w3", "Add the storefront cart badge", SHOP, 20),
            talk("w2", "Why does the invoice total round twice", SHOP, 300),
            talk("w1", "Review the order board migration", SHOP, 4 * HOUR),
            talk(
                "w0",
                "Translate the help pages",
                "/Users/x/work/docs",
                30 * HOUR,
            ),
            talk(
                "wz",
                "Plan the March release",
                "/Users/x/work/a-very-long-folder-name/and/deeper",
                3 * 24 * HOUR,
            ),
        ],
    );
    seen.remember(
        main.home.clone(),
        vec![talk("m1", "Tune the API cache", "/Users/x/work/api", 60)],
    );
    board.rows.selected = 1;
    board
}

fn drawn(board: &Dashboard, width: u16, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| board.draw(frame)).unwrap();
    terminal.backend().buffer().clone()
}

fn text_of(buffer: &Buffer) -> String {
    let area = buffer.area;
    (0..area.height)
        .map(|y| {
            let row: String = (0..area.width).map(|x| buffer[(x, y)].symbol()).collect();
            row.trim_end().to_owned() + "\n"
        })
        .collect()
}

fn screen(board: &Dashboard, width: u16, height: u16) -> String {
    text_of(&drawn(board, width, height))
}

/// The list's own column: what the first 30 columns say.
const LIST: usize = 30;

fn list_of(shown: &str) -> Vec<String> {
    shown
        .lines()
        .map(|l| l.chars().take(LIST).collect::<String>())
        .collect()
}

fn press(board: &mut Dashboard, code: KeyCode) {
    board.press(code);
}

#[test]
fn every_size_is_drawn_and_kept_for_reading() {
    let dir = std::env::var_os(DUMP).map(PathBuf::from);
    for (width, height) in [
        (160, 40),
        (120, 40),
        (100, 40),
        (80, 40),
        (60, 40),
        (160, 24),
        (120, 24),
        (100, 24),
        (80, 24),
        (60, 24),
    ] {
        let shown = screen(&board(), width, height);
        assert_eq!(shown.lines().count(), usize::from(height));
        assert!(
            shown
                .lines()
                .all(|line| line.chars().count() <= usize::from(width))
        );
        if let Some(dir) = &dir {
            std::fs::create_dir_all(dir).unwrap();
            std::fs::write(dir.join(format!("screen-{width}x{height}.txt")), &shown).unwrap();
        }
    }
}

#[test]
fn the_header_names_the_folder_and_the_profile_that_starts_in_it() {
    let shown = screen(&board(), 120, 30);
    let header = shown.lines().nth(1).unwrap();
    assert!(header.trim_start().starts_with("envai "), "{header}");
    assert!(header.ends_with("~/work/shop uses work"), "{header}");
}

#[test]
fn a_profile_takes_two_lines_its_name_with_its_limit_and_its_plan() {
    let shown = screen(&board(), 120, 40);
    let lines = list_of(&shown);
    let at = |name: &str| lines.iter().skip(2).position(|l| l.contains(name)).unwrap() + 2;
    assert!(lines[at("main")].contains("65%"), "{shown}");
    assert!(lines[at("main") + 1].contains("Claude Max 5x"), "{shown}");
    assert!(
        lines[at("work")].contains("90% week") && lines[at("work") + 1].contains("Claude Team")
    );
    assert!(
        lines[at("codex")].trim_end().ends_with('—') && lines[at("codex") + 1].contains("Codex")
    );
    assert!(
        lines[at("antigravity")].trim_end().ends_with('—'),
        "no limit data: {shown}"
    );
    assert!(lines[at("antigravity") + 1].contains("Antigravity"));
    assert!(!shown.contains("▶"), "the counters are gone");
}

#[test]
fn a_dot_says_whether_sessions_run() {
    let shown = screen(&board(), 120, 40);
    let list = list_of(&shown);
    let line = |name: &str| list.iter().find(|l| l.contains(name)).unwrap().to_owned();
    assert!(line(" main").contains("● main"), "{shown}");
    assert!(line(" codex").contains("● codex"));
    assert!(
        line(" antigravity").contains("○ antigravity"),
        "none running: {shown}"
    );
}

#[test]
fn a_limit_is_amber_from_60_and_red_from_85_and_the_number_says_so_too() {
    let level = |five: u8| {
        let mut board = board();
        let home = home("claude-work");
        board.seen.measure(home, Some(limits(five, 0)));
        let buffer = drawn(&board, 120, 40);
        let shown = text_of(&buffer);
        let row = list_of(&shown)
            .into_iter()
            .skip(2)
            .find(|l| l.contains("work"))
            .unwrap();
        assert!(row.contains(&format!("{five}%")), "{row}");
        let y = list_of(&shown)
            .iter()
            .skip(2)
            .position(|l| l.contains("work"))
            .unwrap()
            + 2;
        let x = row[..row.find(&format!("{five}%")).unwrap()]
            .chars()
            .count() as u16;
        buffer[(x, y as u16)].fg
    };
    let paint = board().look.paint;
    let [text, amber, red] = [Role::Text, Role::Amber, Role::Red].map(|role| paint.role(role));
    assert_eq!(level(0), text);
    assert_eq!(level(59), text);
    assert_eq!(level(60), amber);
    assert_eq!(level(84), amber);
    assert_eq!(level(85), red);
    assert_eq!(level(100), red);
}

#[test]
fn an_unread_limit_is_a_dash_in_the_muted_colour() {
    let mut board = board();
    board.rows.selected = 3;
    let buffer = drawn(&board, 120, 40);
    let shown = text_of(&buffer);
    assert!(shown.contains("reading Antigravity usage…"), "{shown}");
    let list = list_of(&shown);
    let list_dash = list.iter().find(|l| l.contains("antigravity")).unwrap();
    assert!(list_dash.trim_end().ends_with('—'));
    let x = list_dash.chars().position(|c| c == '—').unwrap() as u16;
    let y = list.iter().position(|l| l.contains("antigravity")).unwrap() as u16;
    assert_eq!(buffer[(x, y)].fg, board.look.paint.role(Role::Label));
}

#[test]
fn a_known_limit_without_a_share_says_why_and_a_refused_one_is_full() {
    let mut board = board();
    let mut unknown = limits(0, 0);
    unknown.five_hours.cap = None;
    unknown.week.cap = None;
    board.seen.measure(home("claude-work"), Some(unknown));
    let shown = screen(&board, 120, 40);
    assert!(
        shown.contains("no refusal seen yet, so the share is not known"),
        "{shown}"
    );
    let mut refused = limits(0, 0);
    refused.five_hours.reached = true;
    refused.five_hours.cap = None;
    board.seen.measure(home("claude-work"), Some(refused));
    let shown = screen(&board, 120, 40);
    assert!(
        shown.contains("100%") && shown.contains("reached"),
        "{shown}"
    );
}

#[test]
fn the_details_have_the_gauges_with_their_tokens_and_resets() {
    let shown = screen(&board(), 120, 40);
    let gauge = |part: &str| shown.lines().find(|l| l.contains(part) && l.contains('━'));
    let line = |part: &str| gauge(part).unwrap().to_owned();
    let five = line("5 h ");
    assert!(
        five.contains("━")
            && five.contains("30%")
            && five.contains("300k tokens")
            && five.contains("resets in 2"),
        "{five}"
    );
    let week = line("week ");
    assert!(
        week.contains("90%") && week.contains("9.0M tokens") && week.contains("reset unknown"),
        "{week}"
    );
    assert!(
        shown.contains("LIMITS ──"),
        "a heading with its rule: {shown}"
    );
}

#[test]
fn the_title_says_the_name_plan_account_and_how_long_the_login_lasts() {
    let shown = screen(&board(), 140, 40);
    let title = shown
        .lines()
        .find(|l| l.contains("work@example.com"))
        .unwrap()
        .to_owned();
    assert!(
        title.contains("Claude Team") && title.contains("login for 18"),
        "{title}"
    );
    let mut soon = board();
    soon.seen.learn(
        home("claude-work"),
        Some(now() + Duration::from_secs(3 * 24 * HOUR)),
    );
    assert!(screen(&soon, 140, 40).contains("login ends in 3"));
    soon.seen
        .learn(home("claude-work"), Some(now() - Duration::from_secs(HOUR)));
    let shown = screen(&soon, 140, 40);
    assert!(
        shown.contains("login ended") && shown.contains("/login in Claude renews it"),
        "{shown}"
    );
}

#[test]
fn sessions_of_one_folder_differ_by_title_and_the_current_one_is_marked() {
    let shown = screen(&board(), 140, 40);
    let rows: Vec<&str> = shown
        .lines()
        .filter(|l| l.contains("~/work/shop"))
        .collect();
    assert!(rows.len() >= 3, "{shown}");
    for title in [
        "Add the storefront cart badge",
        "Why does the invoice total",
        "Review the order board",
    ] {
        assert_eq!(
            rows.iter().filter(|r| r.contains(title)).count(),
            1,
            "{title}\n{shown}"
        );
    }
    let this: Vec<&&str> = rows.iter().filter(|r| r.contains("← this")).collect();
    assert_eq!(this.len(), 1, "{shown}");
    assert!(this[0].contains("Why does the invoice total"));
    assert!(
        rows.iter()
            .any(|r| r.contains("● now") && r.contains("VS Code")),
        "{shown}"
    );
    assert!(
        rows.iter()
            .any(|r| r.contains("● 4\u{a0}h") && r.contains("terminal")),
        "{shown}"
    );
    let closed = shown
        .lines()
        .find(|l| l.contains("Translate the help pages"))
        .unwrap();
    assert!(
        closed.contains("○ 1\u{a0}d") && closed.contains("~/work/docs"),
        "{closed}"
    );
}

#[test]
fn a_session_that_is_not_this_one_has_no_mark_and_none_without_a_session_id() {
    let mut board = board();
    board.seen.this_session = None;
    assert!(!screen(&board, 140, 40).contains("← this"));
}

#[test]
fn a_codex_session_with_no_conversation_found_is_listed_untitled() {
    let mut board = board();
    board.rows.selected = 2;
    let shown = screen(&board, 140, 40);
    assert!(
        shown
            .lines()
            .any(|row| row.contains("untitled") && row.contains("~/work/api")),
        "{shown}"
    );
    board.rows.selected = 3;
    assert!(screen(&board, 140, 40).contains("No conversations kept"));
}

#[test]
fn the_footer_has_the_profiles_keys_at_the_left_and_the_global_ones_at_the_right() {
    let shown = screen(&board(), 140, 40);
    let line = shown.lines().find(|l| l.contains("enter open")).unwrap();
    for key in ["enter open", "u stop using here", "h history"] {
        assert!(line.contains(key), "{key}: {line}");
    }
    let (left, right) = line.split_at(line.find(", settings").unwrap());
    assert!(
        right.contains("? all keys") && right.trim_end().ends_with("q quit"),
        "{line}"
    );
    assert!(!left.contains("q quit") && left.ends_with("    "));
    for lesser in ["r rename", "n new", "t board", "x remove", "R rooms"] {
        assert!(!shown.contains(lesser), "{lesser} is on the page of keys");
    }
}

#[test]
fn a_narrow_footer_puts_the_global_keys_under_the_profiles() {
    let shown = screen(&board(), 60, 40);
    let lines: Vec<&str> = shown.lines().collect();
    let at = lines.iter().position(|l| l.contains("enter open")).unwrap();
    assert!(!lines[at].contains("q quit"), "{shown}");
    assert!(
        lines[at + 1..]
            .iter()
            .any(|l| l.contains(", settings") && l.trim_end().ends_with("q quit")),
        "{shown}"
    );
}

#[test]
fn the_selection_has_a_bar_in_the_profiles_colour_and_a_lighter_ground() {
    let mut board = board();
    let paint = board.look.paint;
    let buffer = drawn(&board, 120, 40);
    let shown = text_of(&buffer);
    let y = shown
        .lines()
        .position(|l| l.contains("● work") || l.contains("○ work"))
        .unwrap() as u16;
    let bar = &buffer[(0, y)];
    assert_eq!(bar.symbol(), "▌");
    assert_eq!(bar.fg, paint.hue(1));
    assert_eq!(buffer[(5, y)].bg, paint.role(Role::Selected));
    let main_y = shown.lines().position(|l| l.contains(" main")).unwrap() as u16;
    assert_ne!(buffer[(0, main_y)].symbol(), "▌");
    assert_ne!(buffer[(5, main_y)].bg, paint.role(Role::Selected));
    assert_eq!(buffer[(60, 10)].bg, paint.role(Role::Ground));

    board.wear(Look::new(SKINS, SKINS[0], Depth::None));
    let buffer = drawn(&board, 120, 40);
    assert_eq!(buffer[(0, y)].symbol(), "▌", "the bar needs no colour");
    for (x, y) in [(0, y), (5, y), (5, main_y)] {
        assert_eq!(buffer[(x, y)].fg, ratatui::style::Color::Reset);
        assert_eq!(buffer[(x, y)].bg, ratatui::style::Color::Reset);
    }
}

#[test]
fn under_100_columns_the_details_stand_under_the_list_and_still_read() {
    let wide = screen(&board(), 100, 40);
    let narrow = screen(&board(), 99, 40);
    let col = |shown: &str, part: &str| {
        let line = shown.lines().find(|l| l.contains(part)).unwrap();
        line.chars().take_while(|_| true).position(|_| false);
        line.find(part).unwrap()
    };
    assert!(col(&wide, "LIMITS") > 20, "beside the list: {wide}");
    assert!(col(&narrow, "LIMITS") < 5, "under the list: {narrow}");
    for width in [80, 60] {
        let shown = screen(&board(), width, 40);
        for part in [
            "LIMITS",
            "SESSIONS",
            "Add the",
            "← this",
            "enter open",
            "q quit",
        ] {
            assert!(shown.contains(part), "{part} at {width}\n{shown}");
        }
    }
    let at = |width| screen(&board(), width, 40);
    assert!(
        at(90).contains("terminal") && at(90).contains("~/work/docs"),
        "all columns"
    );
    let at_80 = at(80);
    assert!(
        !at_80.contains("terminal") && at_80.contains("~/work/docs"),
        "app first: {at_80}"
    );
    assert!(at_80.contains("Add the storefront cart badge"), "{at_80}");
    assert!(!at(70).contains("~/work/docs"), "then the folder");
}

#[test]
fn what_does_not_fit_stays_a_page_key_away() {
    let mut board = board();
    let before = screen(&board, 100, 24);
    assert!(before.contains("pgdn"), "{before}");
    for _ in 0..4 {
        press(&mut board, KeyCode::PageDown);
    }
    let after = screen(&board, 100, 24);
    assert!(
        after.contains("pgup back") && !after.contains("pgdn"),
        "{after}"
    );
}

/// What a gauge row draws between its name and its share, as the screen has it.
fn gauge_of(shown: &str, name: &str) -> (usize, usize) {
    let gauge = |l: &&str| l.contains(name) && l.contains('━');
    let line = shown.lines().find(gauge).unwrap();
    (line.matches('━').count(), line.matches('─').count())
}

#[test]
fn a_gauge_reads_without_colour_the_filled_part_is_heavy_and_the_empty_part_light() {
    let shown = screen(&board(), 160, 40);
    let (filled, empty) = gauge_of(&shown, "5 h ");
    let width = filled + empty;
    assert!(width >= 20, "{shown}");
    let share = filled as f64 / width as f64;
    assert!(
        (0.25..=0.35).contains(&share),
        "30% drew {filled} of {width}"
    );
    let (filled, empty) = gauge_of(&shown, "week ");
    let share = filled as f64 / (filled + empty) as f64;
    assert!(
        (0.85..=0.95).contains(&share),
        "90% drew {filled} of {width}"
    );
}

#[test]
fn stacked_the_limits_and_three_sessions_come_before_the_rest() {
    let shown = screen(&board(), 80, 24);
    for part in [
        "5 h ",
        "week ",
        "Add the storefront",
        "Why does the invoice",
        "Review the order",
    ] {
        assert!(shown.contains(part), "{part} is missing\n{shown}");
    }
}

#[test]
fn stacked_a_blank_line_parts_the_list_from_the_details_title() {
    let shown = screen(&board(), 80, 24);
    let lines: Vec<&str> = shown.lines().collect();
    let title = lines
        .iter()
        .position(|l| l.contains("work@example.com"))
        .unwrap();
    assert!(lines[title - 1].trim().is_empty(), "{shown}");
}

#[test]
fn at_60_columns_no_phrase_is_cut_and_the_login_stays_whole() {
    let shown = screen(&board(), 60, 40);
    for line in shown.lines() {
        for cut in ["rese ", "resets i ", "login fo "] {
            assert!(!line.contains(cut), "{line}");
        }
    }
    let gauge = |l: &&str| l.contains("5 h ") && l.contains('━');
    let five = shown.lines().find(gauge).unwrap();
    assert!(
        !five.contains("resets in") || five.contains("min") || five.contains(" h"),
        "{five}"
    );
    let login = shown.lines().find(|l| l.contains("login for")).unwrap();
    assert!(login.contains("login for 18"), "{login}");
}

#[test]
fn usage_panel_scrolls_profiles_and_closes_without_changing_selection() {
    let mut dashboard = board();
    let selected = dashboard.rows.selected;
    let (main, antigravity) = ("main   Claude", "antigravity   Antigravity");
    press(&mut dashboard, KeyCode::Char('L'));
    let shown = screen(&dashboard, 120, 38);
    assert!(
        shown.contains("Usage and limits") && shown.contains(main),
        "{shown}"
    );
    press(&mut dashboard, KeyCode::Down);
    assert!(!screen(&dashboard, 120, 38).contains(main));
    for _ in 0..9 {
        press(&mut dashboard, KeyCode::Down);
    }
    let last = screen(&dashboard, 120, 38);
    assert!(last.contains(antigravity), "it stops at the last\n{last}");
    press(&mut dashboard, KeyCode::Up);
    assert!(screen(&dashboard, 120, 38).contains("codex   Codex"));
    for key in [KeyCode::Esc, KeyCode::Char('q')] {
        press(&mut dashboard, KeyCode::Char('L'));
        press(&mut dashboard, key);
        assert!(!screen(&dashboard, 120, 38).contains("Usage and limits"));
        assert_eq!(dashboard.rows.selected, selected);
    }
}

/// One gauge for every agent: no stamp of UTC, and the age of what was told.
#[test]
fn the_usage_page_draws_every_agent_the_same_way() {
    use envai::core::{
        usage::{Reported, Usage},
        utc,
    };
    let mut board = board();
    let told = |group: Option<&str>| Usage::Reported {
        observed: utc::written(now() - Duration::from_secs(120)),
        windows: vec![Reported {
            group: group.map(str::to_owned),
            name: "primary".into(),
            minutes: Some(300),
            percent: 47.0,
            resets: Some(NOW + 2 * HOUR + 600),
        }],
    };
    board.seen.usage.insert(home("codex"), told(None));
    let antigravity = told(Some("Gemini"));
    board.seen.usage.insert(home("antigravity"), antigravity);
    press(&mut board, KeyCode::Char('L'));
    for down in 0..4 {
        let page = screen(&board, 120, 60);
        for word in ["UTC", "observed", "2027-"] {
            assert!(!page.contains(word), "{word}\n{page}");
        }
        let under = |name: &str| -> Vec<String> {
            let lines = page.lines().skip_while(|l| !l.contains(name));
            lines.take(5).map(str::to_owned).collect()
        };
        for (n, title, source) in [
            (2, "codex   Codex", "Codex's own report · 2 min ago"),
            (
                3,
                "antigravity   Antigravity",
                "Antigravity's own report · 2 min ago",
            ),
        ] {
            if n < down {
                continue;
            }
            let block = under(title).join("\n").replace('\u{a0}', " ");
            assert!(
                block.contains('━')
                    && block.contains("47%")
                    && block.contains("resets in 2 h 10 min")
                    && block.contains(source),
                "{down} {title}\n{page}"
            );
        }
        press(&mut board, KeyCode::Down);
    }
}

#[test]
fn codex_windows_follow_duration_and_expire_separately() {
    use envai::core::{
        usage::{Reported, Usage},
        utc,
    };
    let mut board = board();
    board.rows.selected = 2;
    let report = |windows| Usage::Reported {
        observed: utc::written(now() - Duration::from_secs(120)),
        windows,
    };
    let week = Reported {
        group: None,
        name: "primary".into(),
        minutes: Some(10080),
        percent: 42.0,
        resets: None,
    };
    let five = Reported {
        group: None,
        name: "secondary".into(),
        minutes: Some(300),
        percent: 78.0,
        resets: Some(NOW + 60),
    };
    board
        .seen
        .usage
        .insert(home("codex"), report(vec![week.clone(), five.clone()]));
    let page = screen(&board, 130, 40);
    assert_eq!(page.matches("78%").count(), 2, "{page}");
    assert!(
        page.contains("week")
            && page.contains("42%")
            && page.contains("reset unknown")
            && page.contains("Codex's own report")
            && page.contains("2\u{a0}min ago")
            && page.contains("resets in 1"),
        "{page}"
    );
    board.rows.profiles[2].name = "codex-extra-long-profile".into();
    let narrow = screen(&board, 22, 40);
    assert!(
        narrow.contains("42%") && narrow.matches("78%").count() == 2,
        "{narrow}"
    );
    let of_the_long = |page: &str| -> String {
        let rows = list_of(page);
        let row = rows.iter().find(|l| l.contains("codex-extra"));
        row.unwrap().trim_end().to_owned()
    };
    let page = screen(&board, 130, 40);
    let row = of_the_long(&page);
    assert!(
        row.ends_with("codex-extra-long-pro… 78%"),
        "the window's name gives way to the profile's: {row}"
    );
    board.rows.profiles[2].name = "codex".into();
    board.seen.now += Duration::from_secs(60);
    let page = screen(&board, 130, 40);
    assert!(!page.contains("78%") && page.contains("42%"), "{page}");
    board
        .seen
        .usage
        .insert(home("codex"), report(vec![week.clone()]));
    let page = screen(&board, 130, 40);
    assert!(
        list_of(&page)
            .iter()
            .any(|l| l.contains("codex") && l.trim_end().ends_with("42% week"))
            && page.matches("42%").count() == 2,
        "the week stands in the list, and is said to be it: {page}"
    );
    board.seen.usage.insert(home("codex"), report(vec![five]));
    assert!(screen(&board, 130, 40).contains("out of date"));
    board.seen.usage.insert(
        home("codex"),
        report(vec![
            Reported {
                minutes: None,
                ..week.clone()
            },
            Reported {
                minutes: Some(81),
                ..week
            },
        ]),
    );
    let page = screen(&board, 130, 40);
    assert!(
        page.contains("unknown") && page.contains("42% 81 min") && page.matches("42%").count() == 3,
        "{page}"
    );
    board.seen.now += Duration::from_secs(7 * 86400);
    assert!(screen(&board, 130, 40).contains("out of date"));
}

#[test]
fn antigravitys_groups_of_models_have_their_own_windows() {
    use envai::core::{
        usage::{Reported, Usage},
        utc,
    };
    let mut board = board();
    board.rows.selected = 3;
    let window = |group: &str, minutes, percent, resets| Reported {
        group: Some(group.into()),
        name: "named".into(),
        minutes,
        percent,
        resets,
    };
    let mut told = |windows| {
        let usage = Usage::Reported {
            observed: utc::written(now() - Duration::from_secs(120)),
            windows,
        };
        board.seen.usage.insert(home("antigravity"), usage);
        let page = screen(&board, 130, 40);
        let list = list_of(&page);
        let row = list.iter().skip(2).find(|l| l.contains("antigravity"));
        let row = row.unwrap().trim_end().to_owned();
        (page, row)
    };
    let five = window("Gemini", Some(300), 12.0, Some(NOW + 2 * HOUR));
    let week = window("Gemini", Some(10080), 99.0, Some(NOW + 3 * HOUR));
    let other = window("Claude and GPT", Some(300), 34.0, None);
    let unused = window("Claude and GPT", Some(10080), 0.0, None);
    let (page, row) = told(vec![five, week.clone(), other, unused.clone()]);
    assert!(row.ends_with(" 99% week"), "the fullest of all: {row}");
    let line = |name: &str| {
        let found = page.lines().find(|l| l.contains(name));
        found.unwrap_or_else(|| panic!("{name}\n{page}")).to_owned()
    };
    assert!(line("Gemini 5 h").contains("resets in 2\u{a0}h"));
    assert!(line("Gemini week").contains("99%") && line("Gemini week").contains("resets in 3"));
    assert!(line("Claude and GPT 5 h").contains("reset unknown"));
    assert!(line("Claude and GPT week").contains("not used yet"));
    assert!(page.contains("Antigravity's own report · 2\u{a0}min ago"));
    let gauge = |name: &str| {
        let line = line(name);
        line.chars().position(|c| "━─".contains(c)).unwrap()
    };
    assert_eq!(gauge("Gemini 5 h"), gauge("Claude and GPT week"), "{page}");

    let (_, row) = told(vec![unused, week]);
    assert!(row.ends_with("99% week"), "the fullest week: {row}");
    let (page, row) = told(vec![window("Gemini", None, 50.0, None)]);
    assert!(
        page.contains("Gemini named") && row.ends_with("50% named"),
        "{page}"
    );
}

#[test]
fn codex_missing_reports_do_not_replace_neighbours() {
    use envai::core::usage::Usage;
    let mut board = board();
    board.rows.selected = 2;
    assert!(screen(&board, 130, 40).contains("reading Codex usage"));
    let tmp = tempfile::tempdir().unwrap();
    let subject = envai::core::usage::Subject {
        profile: tmp.path().into(),
        home: tmp.path().into(),
        cache_dir: tmp.path().into(),
        program: envai::core::own_program::OwnProgram::OnPath,
    };
    let read = || envai::core::usage::codex(&subject, now());
    let new = read();
    std::fs::write(tmp.path().join("sessions"), "invalid").unwrap();
    for (usage, text) in [
        (new, "no Codex report yet"),
        (Usage::Activity { recent_files: 1 }, "no Codex report yet"),
        (read(), "cannot read Codex usage"),
    ] {
        board.seen.usage.insert(home("codex"), usage);
        let page = screen(&board, 130, 40);
        assert!(page.contains(text) && !page.contains(" 0%"), "{page}");
    }
    board.rows.selected = 1;
    let page = screen(&board, 130, 40);
    assert!(page.contains("an estimate") && page.contains("300k tokens"));
    board.rows.selected = 3;
    for (usage, text) in [
        (
            Usage::Activity { recent_files: 1 },
            "no Antigravity report yet",
        ),
        (Usage::Unavailable, "cannot read Antigravity usage"),
    ] {
        board.seen.usage.insert(home("antigravity"), usage);
        assert!(screen(&board, 130, 40).contains(text));
    }
    board.press(KeyCode::Char('h'));
    assert!(board.message.is_none() && board.mode == envai::ui::dashboard::Mode::Browse);
}

#[test]
fn conversations_still_looked_for_are_not_called_none() {
    let mut board = board();
    board.seen.live.clear();
    board.rows.selected = 2;
    let page = screen(&board, 130, 40);
    assert!(
        page.contains("Looking for its conversations…") && !page.contains("No conversations kept"),
        "{page}"
    );
    board.press(KeyCode::Char('h'));
    let said = board.message.clone().unwrap().unwrap();
    assert!(said.contains("Still looking"), "{said}");
    board.seen.remember(home("codex"), vec![]);
    let page = screen(&board, 130, 40);
    assert!(
        page.contains("No conversations kept") && !page.contains("Looking for"),
        "{page}"
    );
    board.press(KeyCode::Char('h'));
    let said = board.message.clone().unwrap().unwrap();
    assert!(said.contains("no conversations"), "{said}");
    // The last one gone takes the list along.
    board
        .seen
        .remember(home("codex"), vec![talk("a", "First thread", SHOP, 10)]);
    assert!(screen(&board, 130, 40).contains("First thread"));
    board.seen.remember(home("codex"), vec![]);
    assert!(!screen(&board, 130, 40).contains("First thread"));
}

#[test]
fn codex_history_matches_by_id_and_blocks_open_or_missing_folders() {
    let mut board = board();
    board.rows.selected = 2;
    board.seen.live.insert(
        home("codex"),
        vec![session("a", SHOP, 10, None), session("", SHOP, 4, None)],
    );
    board.seen.remember(
        home("codex"),
        vec![
            talk("a", "First thread", SHOP, 10),
            talk("b", "Second thread", SHOP, 80),
        ],
    );
    let page = screen(&board, 130, 40);
    for name in ["First thread", "Second thread"] {
        assert_eq!(page.matches(name).count(), 1, "{page}");
    }
    // Only the one whose id is not known is not named.
    assert_eq!(page.matches("untitled").count(), 1, "{page}");
    board.press(KeyCode::Char('h'));
    assert!(screen(&board, 130, 40).contains("open now"));
    assert!(board.press(KeyCode::Enter).is_none());
    board.press(KeyCode::Down);
    assert!(board.press(KeyCode::Enter).is_none());
    assert!(screen(&board, 130, 40).contains("folder"));
}

#[test]
fn every_arrow_moves_the_selection_no_further_than_the_ends() {
    let mut board = board();
    let last = board.rows.profiles.len() - 1;
    for (back, on) in [
        (KeyCode::Up, KeyCode::Down),
        (KeyCode::Left, KeyCode::Right),
        (KeyCode::Char('k'), KeyCode::Char('j')),
    ] {
        board.rows.selected = 0;
        press(&mut board, on);
        assert_eq!(board.rows.selected, 1, "{on:?}");
        press(&mut board, back);
        press(&mut board, back);
        assert_eq!(board.rows.selected, 0, "{back:?}");
        board.rows.selected = last;
        press(&mut board, on);
        assert_eq!(board.rows.selected, last, "{on:?}");
    }
}
