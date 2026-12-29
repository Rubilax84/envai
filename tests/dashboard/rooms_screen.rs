//! The room list and reader, driven entirely by snapshots and keys.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use envai::core::room::entry::{Entry, Kind, Stance};
use envai::core::room::list::{Details, Link, RoomSummary, Snapshot};
use envai::core::room::tail::Tail;
use envai::core::room::turns::{Ending, State};
use envai::ui::dashboard::{Action, Dashboard, Here, Mode, Role, RoomAsk};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode::*;

const NOW: u64 = 1_800_000_000;
const DAY: u64 = 86400;
const TURN: State = State::Turn {
    speaker: 1,
    round: 2,
};
const CODES: &str = "\x1b]52;c;aGk=\x07\x1b[2J\u{009b}\u{202e}";

fn closed(due: bool) -> State {
    State::Closed {
        scribe: 0,
        ending: Ending::Consensus,
        summary_due: due,
    }
}

fn board() -> Dashboard {
    let here = Here {
        dir: "/home/dev/atlas".into(),
        starts: vec![],
    };
    let mut board = Dashboard::new(vec![], here, Path::new("/home/dev"));
    board.seen.now = SystemTime::UNIX_EPOCH + Duration::from_secs(NOW);
    board
}

fn buffer(board: &Dashboard, w: u16, h: u16) -> ratatui::buffer::Buffer {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|frame| board.draw(frame)).unwrap();
    terminal.backend().buffer().clone()
}

fn screen(board: &Dashboard, w: u16, h: u16) -> String {
    let buf = buffer(board, w, h);
    (0..h)
        .map(|y| {
            let line: String = (0..w).map(|x| buf[(x, y)].symbol()).collect();
            line.trim_end().to_owned() + "\n"
        })
        .collect()
}

fn row(name: &str, topic: &str, state: State, age: u64) -> RoomSummary {
    RoomSummary {
        name: name.into(),
        details: Ok(Details {
            topic: topic.into(),
            turn_limit: 12,
            members: vec!["Ada".into(), "Lin".into(), "Sam".into()],
            dropped: vec![],
            last_at: Some(NOW - age),
            left: None,
            from: Some("Ada".into()),
            has_summary: state.awaited().is_none(),
            decision: None,
            state,
            count: 4,
            review: None,
            next: None,
        }),
    }
}

fn rooms() -> Vec<RoomSummary> {
    let mut search = row("search", "How should we rank search results?", TURN, 360);
    search.details.as_mut().unwrap().dropped.push("Sam".into());
    let mut waiting = row("storage", "Keeping history on disk", closed(true), 3600);
    waiting.details.as_mut().unwrap().dropped.push("Sam".into());
    vec![
        row("archive", "Data migration", closed(false), 10 * DAY),
        row("index", "Indexing Markdown", closed(false), 3 * DAY),
        waiting,
        search,
        row("layout", "Keyboard navigation", closed(false), 7200),
        row("labels", "Names for the new commands", TURN, 1200),
        RoomSummary {
            name: "broken".into(),
            details: Err("Could not read the room setup".into()),
        },
    ]
}

fn entry(id: u64, from: &str, kind: Kind, stance: Option<Stance>, text: &str) -> Entry {
    Entry {
        id,
        at: NOW - 600 + id * 60,
        from: from.into(),
        kind,
        stance,
        text: text.into(),
    }
}

fn transcript() -> Tail {
    let mut log = Tail::default();
    log.name = "search".into();
    log.turn_limit = 12;
    log.topic =
        "How should we rank search results?\nConsider both exact and approximate matches.".into();
    log.entries = vec![
        entry(
            1,
            "Ada",
            Kind::Say,
            Some(Stance::Open),
            "Start with **exact matches**. What should break ties?",
        ),
        entry(
            2,
            "Lin",
            Kind::Say,
            Some(Stance::Object),
            "A filename match alone can hide a better result in the body.",
        ),
        entry(
            3,
            "Sam",
            Kind::Dropped,
            None,
            "did not speak within 12 minutes",
        ),
        entry(
            4,
            "Ada",
            Kind::Say,
            Some(Stance::Amend),
            "Use the `filename` only to break ties.",
        ),
    ];
    log
}

fn open(board: &mut Dashboard, log: Tail) {
    board.seen.rooms.rows = Some(rooms());
    board.press(Char('R'));
    board.press(Enter);
    assert_eq!(board.seen.rooms.request().0, Some("search"));
    assert!(screen(board, 80, 24).contains("looking…"));
    board.seen.rooms.receive(Snapshot {
        rows: rooms(),
        transcript: Some(Arc::new(log)),
    });
}

#[test]
fn rooms_badge_uses_the_quarantine_hint_ink() {
    let mut b = board();
    b.seen.quarantine.watch = envai::ui::dashboard::Watching::Outside;
    for rows in [None, Some(rooms())] {
        b.seen.rooms.rows = rows;
        let text = screen(&b, 160, 45);
        let header = text.lines().nth(1).unwrap();
        let buf = buffer(&b, 160, 45);
        let ink = |word| {
            let x = header.split_once(word).unwrap().0.chars().count() as u16;
            buf[(x, 1)].fg
        };
        assert_eq!(ink("rooms:"), ink("the watch"));
    }
}

#[test]
fn rooms_badge_waits_and_counts_only_active_rooms() {
    let mut board = board();
    assert!(screen(&board, 80, 24).contains("rooms: ?"));
    board.press(Char('?'));
    assert!(screen(&board, 80, 24).contains("R rooms"));
    board.press(Char('?'));
    board.press(Char('R'));
    let loading = screen(&board, 80, 24);
    assert!(loading.contains("looking…") && !loading.contains("No rooms yet"));
    board.seen.rooms.rows = Some(vec![]);
    let empty = screen(&board, 80, 24);
    assert!(empty.contains("No rooms yet") && !empty.contains("rooms:"));
    board.seen.rooms.rows = Some(rooms());
    assert!(screen(&board, 80, 24).contains("rooms: 2 open · 1 awaiting summary"));
    board.seen.rooms.rows = Some(vec![row("one", "", TURN, 0)]);
    let one = screen(&board, 80, 24);
    assert!(one.contains("rooms: 1 open") && !one.contains("awaiting summary"));
    board.seen.rooms.rows = Some(vec![row("one", "", closed(false), 0)]);
    assert!(!screen(&board, 80, 24).contains("rooms:"));
    board.seen.rooms.rows = Some(vec![row("one", "", closed(true), 0)]);
    assert!(screen(&board, 80, 24).contains("rooms: 0 open · 1 awaiting summary"));
    board.press(Char('q'));
    assert_eq!(board.mode, Mode::Browse);
}

#[test]
fn unreadable_rooms_say_why_in_the_list_and_in_the_reader() {
    let why = "cannot read /home/dev/rooms: Permission denied";
    let mut board = board();
    board.press(Char('R'));
    board.seen.rooms.fail(why.into());
    let list = screen(&board, 80, 24);
    assert!(
        list.contains(why) && !list.contains("No rooms yet") && !list.contains("looking…"),
        "{list}"
    );
    assert!(list.contains("rooms: ?"), "{list}");
    let narrow = screen(&board, 40, 24);
    assert!(narrow.contains("denied"), "wrapped, not cut: {narrow}");
    board.seen.rooms.receive(Snapshot::default());
    assert!(screen(&board, 80, 24).contains("No rooms yet"));
    let mut board = self::board();
    open(&mut board, transcript());
    board.seen.rooms.fail(why.into());
    let reader = screen(&board, 80, 24);
    assert!(
        reader.contains(why) && !reader.contains("no longer available"),
        "{reader}"
    );
    board.seen.rooms.receive(Snapshot::default());
    assert!(screen(&board, 80, 24).contains("Room no longer available"));
}

#[test]
fn rooms_group_order_and_folds() {
    let mut board = board();
    board.seen.rooms.rows = Some(rooms());
    board.press(Char('R'));
    let shown = screen(&board, 80, 28);
    let mut rest = shown.as_str();
    for label in [
        "› search",
        "6 min ago",
        "waiting on Lin · round 2",
        "Ada, Lin, Sam (dropped)",
        "labels",
        "storage",
        "summary owed by Ada",
        "Sam (dropped)",
        "today",
        "layout",
        "everyone agreed",
        "▾ this week (1)",
        "▸ older (1)",
        "broken",
        "Could not read",
    ] {
        rest = rest
            .split_once(label)
            .unwrap_or_else(|| panic!("{label}\n{shown}"))
            .1;
    }
    let y = shown
        .lines()
        .position(|line| line.contains("broken"))
        .unwrap() as u16;
    assert!(
        buffer(&board, 80, 28)[(5, y)]
            .modifier
            .contains(ratatui::style::Modifier::DIM)
    );
    assert!(shown.contains("Indexing Markdown") && !shown.contains("Data migration"));
    for _ in 0..4 {
        board.press(Down);
    }
    board.press(Enter);
    assert!(!screen(&board, 160, 45).contains("Indexing Markdown"));
    board.press(Enter);
    let week = screen(&board, 160, 45);
    assert!(
        week.contains("Indexing Markdown")
            && week.contains("3 d ago │")
            && !week.contains("Data migration"),
        "{week}"
    );
    board.press(Left);
    assert!(!screen(&board, 160, 45).contains("Indexing Markdown"));
    board.press(Down);
    board.press(Right);
    assert!(screen(&board, 160, 45).contains("Data migration"));
    board.press(End);
    board.press(Enter);
    assert_eq!(board.seen.rooms.request().0, None);
    board.press(Esc);
    assert_eq!(board.mode, Mode::Browse);
}

#[test]
fn rooms_selection_follows_a_name_into_another_group() {
    let mut board = board();
    board.seen.rooms.rows = Some(rooms());
    board.press(Char('R'));
    board.press(Down);
    let mut rows = rooms();
    rows.retain(|r| r.name != "labels");
    rows.push(row("labels", "Now closed", closed(false), 2 * DAY));
    board.seen.rooms.rows = Some(rows);
    let moved = screen(&board, 160, 45);
    assert!(moved.contains("› labels"), "{moved}");
    board.press(Enter);
    assert_eq!(board.seen.rooms.request().0, Some("labels"));
    board.press(Esc);
    assert!(screen(&board, 160, 45).contains("› labels"));
    board.press(Esc);
    assert_eq!(board.seen.rooms.request().0, None);
    assert_eq!(board.mode, Mode::Browse);
}

#[test]
fn rooms_reader_sanitizes_the_full_topic_and_each_message() {
    let mut board = board();
    let mut log = transcript();
    log.topic = format!("first line\nTOPIC {CODES}");
    log.entries[0].text = format!("MESSAGE {CODES}\nsecond line");
    log.entries[0].from = format!("AUTHOR {CODES}");
    log.entries
        .push(entry(5, "person", Kind::Human, None, "Check memory use."));
    log.entries
        .push(entry(6, "bot", Kind::Program, None, "Tests passed."));
    open(&mut board, log);
    let shown = screen(&board, 160, 45);
    for field in ["TOPIC", "MESSAGE", "AUTHOR"] {
        assert!(
            shown.contains(&format!("{field} �]52;c;aGk=��[2J��")),
            "{shown}"
        );
    }
    for text in [
        "second line",
        "objects",
        "dropped",
        "agrees with a change",
        "person",
        "program",
        "ago",
    ] {
        assert!(shown.contains(text), "{shown}");
    }
    assert!(!shown.contains(['\x1b', '\x07', '\u{009b}', '\u{202e}']));
    board.press(Char('q'));
    assert_eq!(board.mode, Mode::Browse);
    assert_eq!(board.seen.rooms.request().0, None);
}

fn append(board: &mut Dashboard, entry: Entry) {
    let mut log = board.seen.rooms.transcript.clone().unwrap();
    Arc::make_mut(&mut log).entries.push(entry);
    board.seen.rooms.receive(Snapshot {
        rows: rooms(),
        transcript: Some(log),
    });
}

#[test]
fn rooms_reader_anchors_and_follows_only_at_the_bottom() {
    let mut board = board();
    let mut log = transcript();
    log.entries[1].text = (0..60)
        .map(|i| format!("ranking line {i:02}"))
        .collect::<Vec<_>>()
        .join("\n");
    open(&mut board, log);
    let draw = |board: &Dashboard| screen(board, 80, 24);
    let initial = draw(&board);
    assert!(initial.contains("Rooms / search · 4 entries · 100%"));
    assert!(initial.contains("ranking line 59") && initial.contains("Use the filename"));
    append(
        &mut board,
        entry(
            5,
            "Ada",
            Kind::Summary,
            None,
            "Decision: prefer exact matches.",
        ),
    );
    assert!(draw(&board).contains("Rooms / search · 5 entries · 100%"));
    assert!(draw(&board).contains("Decision:"));
    append(
        &mut board,
        entry(6, "person", Kind::Human, None, "The latest note."),
    );
    assert!(draw(&board).contains("The latest note."));
    board.press(PageUp);
    let body = |b: &Dashboard| draw(b).lines().skip(4).collect::<Vec<_>>().join("\n");
    let anchored = body(&board);
    assert!(anchored.contains("ranking line") && !anchored.contains("The latest note."));
    append(
        &mut board,
        entry(7, "person", Kind::Human, None, &"later\n".repeat(30)),
    );
    assert_eq!(body(&board), anchored);
    board.press(Up);
    assert_ne!(body(&board), anchored);
    board.press(Down);
    assert_eq!(body(&board), anchored);
    board.press(Home);
    assert!(draw(&board).contains("Consider both"));
    board.press(PageDown);
    assert!(!draw(&board).contains("Consider both"));
    board.press(Char('s'));
    assert!(draw(&board).contains("Decision:"));
    board.press(End);
    assert!(!draw(&board).contains("Decision:"));
    append(
        &mut board,
        entry(8, "person", Kind::Human, None, "At the bottom."),
    );
    assert!(draw(&board).contains("At the bottom."));
    board.press(Esc);
    assert!(draw(&board).contains("› search"));
}

#[test]
fn rooms_render_at_two_sizes() {
    let mut board = board();
    open(&mut board, transcript());
    let list = board_for_list();
    for (w, h) in [(80, 24), (160, 45)] {
        let reader = screen(&board, w, h);
        let index = screen(&list, w, h);
        assert!(
            reader.contains("Topic · 12 min a turn")
                && reader.contains("Consider both")
                && reader.contains("Use the filename"),
            "{reader}"
        );
        assert!(
            index.contains("round 2 · 12 min a turn  Ada, Lin, Sam (dropped)")
                && index.contains("› search")
                && index.contains("older"),
            "{index}"
        );
        if let Some(dir) = std::env::var_os("ENVAI_SCREEN_DIR") {
            for (kind, text) in [("list", index), ("reader", reader)] {
                let file = Path::new(&dir).join(format!("rooms-ui-{kind}-{w}x{h}.txt"));
                std::fs::write(file, text).unwrap();
            }
        }
    }
}

fn board_for_list() -> Dashboard {
    let mut board = board();
    board.seen.rooms.rows = Some(rooms());
    board.press(Char('R'));
    board
}

#[test]
fn rooms_stances_use_distinct_colours() {
    let mut board = board();
    let mut log = transcript();
    log.entries.push(entry(
        5,
        "Lin",
        Kind::Say,
        Some(Stance::Agree),
        "Looks good.",
    ));
    open(&mut board, log);
    let text = screen(&board, 160, 45);
    let buf = buffer(&board, 160, 45);
    for (name, colour) in [
        ("open  ·", board.look.paint.hue(0)),
        ("objects", board.look.paint.role(Role::Red)),
        ("agrees with", board.look.paint.role(Role::Amber)),
        ("agrees  ·", board.look.paint.role(Role::Green)),
    ] {
        let (y, x) = text
            .lines()
            .enumerate()
            .find_map(|(y, l)| {
                l.split_once(name)
                    .map(|(left, _)| (y, left.chars().count()))
            })
            .unwrap();
        assert_eq!(buf[(x as u16, y as u16)].fg, colour, "{name}");
    }
}

#[test]
fn room_rows_use_one_status_muted_members_and_right_aligned_activity() {
    let mut b = board_for_list();
    let text = screen(&b, 80, 24);
    let buf = buffer(&b, 80, 24);
    for redundant in [
        "open · waiting",
        "open · round",
        "closed ·",
        "awaiting summary from",
        "Sam dropped",
        "last message",
    ] {
        assert!(!text.contains(redundant), "{text}");
    }
    let (y, line) = text
        .lines()
        .enumerate()
        .find(|(_, l)| l.contains("waiting on"))
        .unwrap();
    let x = line
        .split_once("Ada, Lin, Sam (dropped)")
        .unwrap()
        .0
        .chars()
        .count();
    assert_eq!(buf[(x as u16, y as u16)].fg, b.look.paint.role(Role::Label));
    for age in ["6 min ago", "1 h ago", "2 h ago"] {
        assert!(text.contains(&format!("{age} │")), "{text}");
    }
    let mut rows = vec![row(
        "fresh",
        &format!("A good topic {}", "oversized".repeat(12)),
        TURN,
        1,
    )];
    for (name, ending) in [
        ("short", Ending::TooFewLeft),
        ("timeout", Ending::OutOfRounds),
    ] {
        rows.push(row(
            name,
            "",
            State::Closed {
                ending,
                scribe: 0,
                summary_due: false,
            },
            2 * 3600 + 33 * 60,
        ));
    }
    b.seen.rooms.rows = Some(rows);
    let text = screen(&b, 80, 24);
    for label in [
        "A good topic…",
        "now │",
        "too few left",
        "rounds ran out",
        "2 h ago │",
    ] {
        assert!(text.contains(label), "{text}");
    }
    assert!(!text.contains("oversized"));
    let mut long = row("big", "", TURN, 0);
    let d = long.details.as_mut().unwrap();
    d.members
        .extend(["Marco".into(), "Tobias".into(), "Alexandra".into()]);
    d.dropped.push("Alexandra".into());
    b.seen.rooms.rows = Some(vec![long]);
    let text = screen(&b, 80, 24);
    assert!(
        text.contains("Alexandra (dropped)") && text.contains("12 min a turn"),
        "{text}"
    );
}

#[test]
fn closed_room_opens_at_summary_heading_or_topic_and_reports_progress() {
    for summary in [true, false] {
        let mut b = board();
        let rows = vec![row("search", "Title", closed(!summary), 0)];
        b.seen.rooms.rows = Some(rows.clone());
        b.press(Char('R'));
        b.press(Enter);
        let mut log = transcript();
        log.entries[0].text = "long discussion\n".repeat(50);
        if summary {
            log.entries
                .push(entry(5, "Ada", Kind::Summary, None, "Decided."));
        }
        b.seen.rooms.receive(Snapshot {
            rows,
            transcript: Some(Arc::new(log)),
        });
        let text = screen(&b, 80, 24);
        let first = text.lines().nth(4).unwrap();
        if summary {
            assert!(
                first.contains("#5  Ada  summary")
                    && text.contains("Rooms / search · 5 entries · 100%"),
                "{text}"
            );
            b.press(Up);
            assert!(
                screen(&b, 80, 24)
                    .lines()
                    .nth(4)
                    .unwrap()
                    .trim_matches(['│', ' '])
                    .is_empty()
            );
            b.press(Down);
            assert_eq!(screen(&b, 80, 24), text);
        } else {
            assert!(
                first.contains("Topic") && text.contains("Rooms / search · 4 entries · 0%"),
                "{text}"
            );
            b.press(PageDown);
            let moved = screen(&b, 80, 24);
            assert!(!moved.contains("· 0%") && !moved.contains("· 100%"));
        }
    }
}

#[test]
fn reader_styles_printable_markdown_and_indents_wrapped_lists() {
    use ratatui::style::Modifier;
    let mut b = board();
    let mut log = transcript();
    log.topic = "## Heading\n**bold** and `code` and **unfinished\n`literal".into();
    log.entries[0].text = ["- ", "* ", "1. "]
        .map(|marker| format!("{marker}{} **wrap**", "x".repeat(71)))
        .join("\n");
    open(&mut b, log);
    let text = screen(&b, 80, 45);
    let buf = buffer(&b, 80, 45);
    for (needle, modifier) in [
        ("Heading", Modifier::BOLD),
        ("bold", Modifier::BOLD),
        ("code", Modifier::ITALIC),
        ("wrap", Modifier::BOLD),
    ] {
        let (y, x) = text
            .lines()
            .enumerate()
            .find_map(|(y, l)| {
                l.split_once(needle)
                    .map(|(before, _)| (y, before.chars().count()))
            })
            .unwrap();
        assert!(
            buf[(x as u16, y as u16)].modifier.contains(modifier),
            "{needle}\n{text}"
        );
    }
    assert!(
        text.contains("bold and code and **unfinished") && text.contains("`literal"),
        "{text}"
    );
    assert_eq!(text.matches("│ >   wrap").count(), 2, "{text}");
    assert!(text.contains("│ >    wrap"), "{text}");
}

/// The rows of the page between its borders, as they are drawn.
fn page_rows(board: &Dashboard, width: u16) -> Vec<String> {
    let text = screen(board, width, 60);
    let inside = |line: &str| {
        Some(
            line.strip_prefix("│ ")?
                .trim_end_matches([' ', '│'])
                .to_owned(),
        )
    };
    let rows = text.lines().filter_map(inside);
    rows.filter(|row| !row.is_empty()).collect()
}

#[test]
fn no_row_of_a_message_passes_for_a_heading() {
    for width in [40, 60, 80] {
        for before in 0..width {
            let mut log = transcript();
            let forged = "**#9  Eve**  person  ·  2 min ago";
            log.topic = format!("t\u{2028}{forged}");
            log.entries.truncate(1);
            log.entries[0].text = format!("{}{forged}\n\n{forged}\r{forged}", "x ".repeat(before));
            let mut board = board();
            open(&mut board, log);
            let rows = page_rows(&board, width as u16);
            assert!(rows.iter().any(|row| row == "> t"), "a line ends there");
            let said = rows.iter().filter(|row| !row.starts_with('>'));
            let said: Vec<&str> = said.map(String::as_str).collect();
            assert_eq!(
                said,
                ["Topic · 12 min a turn", "#1  Ada  open  ·  9 min ago"]
            );
        }
    }
}

#[test]
fn a_reviewed_room_names_its_review_beside_its_status() {
    let mut board = board_for_list();
    let mut reviewed = row("naming", "A name", closed(false), 60);
    reviewed.details.as_mut().unwrap().next = Some("naming.2".into());
    board.seen.rooms.rows = Some(vec![reviewed, row("naming.2", "A name", TURN, 5)]);
    let text = screen(&board, 80, 24);
    assert!(
        text.contains("everyone agreed · reviewed in naming.2 · 12 min a turn"),
        "{text}"
    );
    assert_eq!(text.matches("reviewed in").count(), 1, "{text}");
}

/// The room `naming`, reviewed twice, the last review going on.
fn chain() -> Vec<RoomSummary> {
    let review = |name: &str, number, state, age| {
        let mut room = row(name, "What do we call it?", state, age);
        room.details.as_mut().unwrap().review = Some(Link {
            root: "naming".into(),
            number,
            follows: String::new(),
        });
        room
    };
    let mut first = row("naming", "What do we call it?", closed(false), 9 * DAY);
    first.details.as_mut().unwrap().decision = Some("Call it nest.".into());
    vec![
        first,
        review("naming.2", 2, closed(false), 3 * DAY),
        review("naming.3", 3, TURN, 300),
    ]
}

fn listing(rows: Vec<RoomSummary>) -> Dashboard {
    let mut board = board();
    board.seen.rooms.rows = Some(rows);
    board.press(Char('R'));
    board
}

fn footer(board: &Dashboard) -> String {
    let shown = screen(board, 160, 45);
    shown.lines().last().unwrap().trim().to_owned()
}

fn decided(text: &str) -> Dashboard {
    let mut room = row("layout", "Keyboard navigation", closed(false), 60);
    room.details.as_mut().unwrap().decision = Some(text.into());
    listing(vec![room])
}

#[test]
fn a_decided_room_says_its_decision_under_its_topic() {
    let board = decided("Arrows move, Enter opens.");
    let shown = screen(&board, 80, 24);
    let lines: Vec<&str> = shown.lines().collect();
    let at = lines.iter().position(|l| l.contains("› layout")).unwrap();
    assert!(lines[at].contains("Keyboard navigation"), "{shown}");
    assert!(
        lines[at + 1].contains("  decided: Arrows move, Enter opens."),
        "{shown}"
    );
    assert!(
        lines[at + 2].contains("everyone agreed · 12 min a turn  Ada, Lin, Sam"),
        "{shown}"
    );
}

#[test]
fn on_a_low_screen_the_decision_stays_and_the_members_go() {
    let board = decided("Arrows move and Enter opens the selected room.");
    let low = screen(&board, 40, 12);
    assert!(low.contains("decided: Arrows move and Enter…"), "{low}");
    assert!(low.contains("layout  Keyboard…"), "{low}");
    for left_out in ["everyone agreed", "min a turn", "Ada"] {
        assert!(!low.contains(left_out), "{left_out}\n{low}");
    }
    // One with nothing decided keeps them, however low it is.
    let open = screen(&listing(vec![row("a", "T", TURN, 60)]), 40, 12);
    assert!(open.contains("Ada"), "{open}");
}

#[test]
fn a_decision_without_spaces_is_cut_inside_a_word() {
    let shown = screen(&decided(&"名".repeat(100)), 60, 24);
    let line = shown.lines().find(|l| l.contains("decided")).unwrap();
    let line = line.replace(' ', "");
    assert!(line.contains("名名名") && line.contains('…'), "{shown}");
}

#[test]
fn a_chain_stands_together_with_its_earlier_rooms_in_one_line_each() {
    let board = listing(chain());
    let shown = screen(&board, 100, 24);
    let lines: Vec<&str> = shown.lines().collect();
    let at = lines.iter().position(|l| l.contains("› naming.3")).unwrap();
    assert!(lines[at - 1].contains("open"), "{shown}");
    assert!(lines[at + 1].contains("waiting on Lin"), "{shown}");
    assert!(
        lines[at + 2].contains("  └ naming.2  everyone agreed ")
            && lines[at + 2].contains("3 d ago │"),
        "{shown}"
    );
    assert!(
        lines[at + 3].contains("  └ naming  decided: Call it nest."),
        "{shown}"
    );
    assert!(!shown.contains("older"), "{shown}");
    let label = board.look.paint.role(Role::Label);
    let of = |y: usize| buffer(&board, 100, 24)[(6, y as u16)].fg;
    assert_eq!((of(at + 2), of(at + 3)), (label, label));
    assert_ne!(of(at), label);
}

#[test]
fn an_earlier_room_can_be_read_and_keeps_its_folded_group_open() {
    let mut rows = chain();
    rows.pop();
    let mut board = listing(rows);
    assert!(screen(&board, 100, 24).contains("› ▾ this week (2)"));
    board.press(End);
    assert!(screen(&board, 100, 24).contains("› └ naming "));
    board.press(Enter);
    assert_eq!(board.seen.rooms.request().0, Some("naming"));
    board.press(Esc);
    // The group of the chain is folded as a whole.
    board.press(Left);
    let folded = screen(&board, 100, 24);
    assert!(folded.contains("› ▸ this week (2)") && !folded.contains("naming"));
}

#[test]
fn a_selected_earlier_room_stays_in_sight_when_its_chain_ages() {
    let mut board = listing(chain());
    board.press(End);
    let mut rows = chain();
    rows.pop();
    board.seen.rooms.rows = Some(rows);
    let shown = screen(&board, 100, 24);
    assert!(
        shown.contains("▾ this week (2)") && shown.contains("› └ naming "),
        "{shown}"
    );
}

const DECISION: &str = "Decision of naming, 2026-12-01 10:00: every member agreed\n\n\
     | a | b |\n\tcode\x1b[2J\u{202e}\n";

fn asks(board: &mut Dashboard, key: ratatui::crossterm::event::KeyCode, asked: RoomAsk) {
    assert_eq!(board.press(key), Some(Action::Room(asked)));
}

fn answers(board: &mut Dashboard, asked: RoomAsk, outcome: Result<&str, &str>) {
    let outcome = outcome.map(str::to_owned).map_err(str::to_owned);
    board.answer(&Action::Room(asked), outcome);
}

#[test]
fn no_row_of_a_decision_passes_for_envais_word_on_it() {
    let forged = "Decision of naming.9, 2026-12-02 10:00: every member agreed";
    for before in 0..50 {
        let told = format!(
            "Decision of naming: agreed\n\n> {}{forged}",
            "x ".repeat(before)
        );
        let mut board = listing(chain());
        asks(&mut board, Char('d'), decision_of("naming.3"));
        answers(&mut board, decision_of("naming.3"), Ok(&told));
        let rows = page_rows(&board, 60);
        assert!(rows[1..].iter().all(|row| row.starts_with('>')), "{rows:?}");
    }
}

fn decision_of(name: &str) -> RoomAsk {
    RoomAsk::Decision(name.into())
}

fn can_reopen(name: &str) -> RoomAsk {
    RoomAsk::CanReopen(name.into())
}

#[test]
fn d_shows_the_decision_and_esc_goes_back_to_the_list() {
    let mut board = listing(chain());
    board.press(Down);
    asks(&mut board, Char('d'), decision_of("naming.2"));
    assert!(screen(&board, 100, 24).contains("› └ naming.2"), "not yet");
    answers(&mut board, decision_of("naming.2"), Ok(DECISION));
    let shown = screen(&board, 100, 24);
    for text in [
        "Rooms / naming.2 · decision · 100%",
        "Decision of naming, 2026-12-01 10:00: every member agreed",
        "| a | b |",
        "    code\u{FFFD}[2J\u{FFFD}",
        "esc back",
    ] {
        assert!(shown.contains(text), "{text}\n{shown}");
    }
    assert!(!shown.contains(['\x1b', '\u{202e}', '\t']));
    board.press(Char('x'));
    assert!(matches!(board.mode, Mode::Decision(_)));
    board.press(Esc);
    assert!(screen(&board, 100, 24).contains("› └ naming.2"));
    asks(&mut board, Char('d'), decision_of("naming.2"));
    answers(&mut board, decision_of("naming.2"), Ok(DECISION));
    board.press(Char('q'));
    assert_eq!(board.mode, Mode::Browse);
}

#[test]
fn the_decision_scrolls_by_lines_and_pages_and_stays_within_its_end() {
    let mut board = listing(chain());
    let text: Vec<String> = (1..=100).map(|n| format!("line {n}.")).collect();
    asks(&mut board, Char('d'), decision_of("naming.3"));
    answers(&mut board, decision_of("naming.3"), Ok(&text.join("\n")));
    let mut shows = |key, first: usize| {
        board.press(key);
        let shown = screen(&board, 100, 24);
        let top = shown.lines().find(|l| l.contains("line ")).unwrap();
        assert!(top.contains(&format!("line {first}.")), "{key:?}\n{shown}");
        shown.matches("line ").count()
    };
    let height = shows(Up, 1);
    shows(Down, 2);
    shows(PageDown, 2 + height);
    shows(PageUp, 2);
    let last = 101 - height;
    shows(End, last);
    shows(Down, last);
    shows(PageDown, last);
    shows(Up, last - 1);
    shows(Home, 1);
}

#[test]
fn keys_of_a_room_say_why_nothing_came_of_them() {
    let mut board = listing(chain());
    let why = "nothing is decided yet: naming.3 is not finished yet";
    asks(&mut board, Char('d'), decision_of("naming.3"));
    answers(&mut board, decision_of("naming.3"), Err(why));
    let shown = screen(&board, 100, 24);
    assert!(
        shown.contains(why) && shown.contains("› naming.3"),
        "{shown}"
    );
    board.press(Down);
    assert!(!screen(&board, 100, 24).contains(why), "a key clears it");

    let open = "naming.3 is still open, there is nothing to reopen";
    asks(&mut board, Char('o'), can_reopen("naming.2"));
    answers(&mut board, can_reopen("naming.2"), Err(open));
    let shown = screen(&board, 100, 24);
    assert!(
        shown.contains(open) && shown.contains("› └ naming.2"),
        "{shown}"
    );
    // What was refused before is no word on what is shown next.
    asks(&mut board, Char('d'), decision_of("naming.2"));
    answers(&mut board, decision_of("naming.2"), Ok(DECISION));
    assert!(!screen(&board, 100, 24).contains(open));
}

#[test]
fn o_types_the_new_fact_and_selects_the_review_it_opened() {
    let mut rows = chain();
    rows.pop();
    let mut board = listing(rows.clone());
    board.press(Down);
    asks(&mut board, Char('o'), can_reopen("naming.2"));
    answers(&mut board, can_reopen("naming.2"), Ok(""));
    let shown = screen(&board, 100, 24);
    assert!(
        shown.contains("Reopen naming.2: what is new") && shown.contains("esc cancel"),
        "{shown}"
    );
    let reopen = |fact: &str| RoomAsk::Reopen {
        name: "naming.2".into(),
        fact: fact.into(),
    };
    // Refused as the command refuses it, and what was typed stays.
    asks(&mut board, Enter, reopen(""));
    answers(&mut board, reopen(""), Err("the fact is empty"));
    assert!(screen(&board, 100, 24).contains("the fact is empty"));
    for c in "taken qd".chars() {
        assert_eq!(board.press(Char(c)), None);
    }
    board.press(Backspace);
    let shown = screen(&board, 100, 24);
    assert!(
        shown.contains("taken q▏") && !shown.contains("empty"),
        "{shown}"
    );
    asks(&mut board, Enter, reopen("taken q"));
    answers(&mut board, reopen("taken q"), Err("the disk is full"));
    assert!(screen(&board, 100, 24).contains("taken q▏"));

    asks(&mut board, Enter, reopen("taken q"));
    answers(&mut board, reopen("taken q"), Ok("naming.3"));
    // The list has it only with the next look.
    assert!(!screen(&board, 100, 24).contains("› naming.3"));
    board.seen.rooms.rows = Some(chain());
    let shown = screen(&board, 100, 24);
    for text in [
        "› naming.3",
        "Opened naming.3, a review of naming.2.",
        "envai room start naming.3",
    ] {
        assert!(shown.contains(text), "{text}\n{shown}");
    }
}

#[test]
fn esc_leaves_the_fact_unsaid() {
    let mut board = listing(chain());
    asks(&mut board, Char('o'), can_reopen("naming.3"));
    answers(&mut board, can_reopen("naming.3"), Ok(""));
    board.press(Char('x'));
    assert_eq!(board.press(Esc), None);
    let shown = screen(&board, 100, 24);
    assert!(shown.contains("› naming.3") && !shown.contains("what is new"));
}

#[test]
fn from_the_reader_both_keys_come_back_to_what_was_read() {
    let mut board = board();
    open(&mut board, transcript());
    board.press(Home);
    let before = screen(&board, 80, 24);
    asks(&mut board, Char('d'), decision_of("search"));
    answers(&mut board, decision_of("search"), Ok(DECISION));
    // What is read is still followed, so it is there on the way back.
    assert_eq!(board.seen.rooms.request().0, Some("search"));
    board.press(Esc);
    assert_eq!(screen(&board, 80, 24), before);
    asks(&mut board, Char('o'), can_reopen("search"));
    answers(&mut board, can_reopen("search"), Ok(""));
    assert_eq!(board.seen.rooms.request().0, Some("search"));
    board.press(Esc);
    assert_eq!(screen(&board, 80, 24), before);
    asks(&mut board, Char('o'), can_reopen("search"));
    answers(&mut board, can_reopen("search"), Ok(""));
    let reopen = RoomAsk::Reopen {
        name: "search".into(),
        fact: String::new(),
    };
    asks(&mut board, Enter, reopen.clone());
    answers(&mut board, reopen, Ok("search.2"));
    assert_eq!(
        board.seen.rooms.request().0,
        None,
        "the list, not the reader"
    );
}

#[test]
fn the_keys_of_a_room_do_nothing_where_there_is_none_and_the_footer_says_so() {
    let mut board = listing(rooms());
    let on_a_room = footer(&board);
    assert_eq!(
        on_a_room,
        "↑↓ move   enter read   d decision   o reopen   R L ! , pages   esc close"
    );
    for _ in 0..4 {
        board.press(Down);
    }
    let none = |board: &mut Dashboard, said: &str| {
        assert_eq!(footer(board), said);
        let before = board.mode.clone();
        for key in [Char('d'), Char('o')] {
            assert_eq!(board.press(key), None);
            assert_eq!(board.mode, before);
        }
    };
    let after = "R L ! , pages   esc close";
    none(&mut board, &format!("↑↓ move   enter collapse   {after}"));
    board.press(Enter);
    none(&mut board, &format!("↑↓ move   enter expand   {after}"));
    board.press(Enter);
    board.press(Down);
    assert_eq!(
        footer(&board),
        "↑↓ move   enter read   ← collapse   d decision   o reopen   R L ! , pages   esc close"
    );
    board.press(End);
    none(&mut board, &format!("↑↓ move   {after}"));
    none(&mut listing(vec![]), "R L ! , pages   esc close");

    let mut board = self::board();
    open(&mut board, transcript());
    let reading = "↑↓ scroll   PgUp/PgDn page   Home/End jump   s summary   ";
    assert_eq!(
        footer(&board),
        format!("{reading}d decision   o reopen   R L ! , pages   esc list")
    );
    // The room that was read is gone; the list has another one selected.
    board.seen.rooms.rows = Some(chain());
    none(&mut board, &format!("{reading}R L ! , pages   esc list"));
}

/// The topic is read from its beginning until somebody speaks; then the room
/// is followed, unless one went to a place in it.
#[test]
fn an_open_room_nobody_spoke_in_opens_at_the_start_of_its_topic() {
    let silent = |lines: usize| {
        let mut log = transcript();
        log.entries.clear();
        log.topic = (0..lines).map(|n| format!("topic {n:02}.\n")).collect();
        log
    };
    let draw = |board: &Dashboard| screen(board, 80, 24);
    let spoken = |board: &mut Dashboard| {
        append(board, entry(1, "Ada", Kind::Say, None, "The first word."));
        draw(board)
    };
    for first in [None, Some(Home), Some(Down)] {
        let mut board = board();
        open(&mut board, silent(60));
        let shown = draw(&board);
        assert!(
            shown.contains("topic 00.") && shown.contains("· 0% "),
            "{shown}"
        );
        if let Some(key) = first {
            board.press(key);
            draw(&board);
        }
        let follows = spoken(&mut board).contains("The first word.");
        assert_eq!(follows, first.is_none(), "{first:?}");
    }
    let mut board = board();
    open(&mut board, silent(60));
    board.press(End);
    assert!(draw(&board).contains("topic 59."), "End is still its end");
}
