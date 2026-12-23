//! Every key of the main screen and what it is called: the one list that the
//! footer and the page of all keys are both made from. What a key does is in
//! `press`, `profile_keys` and `absent`; a test presses every key and looks
//! for it here.

use super::footer::Pair;
use super::next::Facts;
use crate::core::profile::{Kind, Profile};
use crate::core::talks::has_history;

/// What a key is about, in the order the page has them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Section {
    /// The selected profile, or the agent without one.
    Profile,
    Envai,
    Screens,
}

impl Section {
    pub(super) const ALL: [Self; 3] = [Self::Profile, Self::Envai, Self::Screens];
}

/// Whether the footer has it too, wherever it does something.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Footer {
    Shows,
    LeavesOut,
    /// Only where the main screen has no details of its own.
    ShowsWithoutDetails,
}
use Footer::{LeavesOut, Shows, ShowsWithoutDetails};

impl Footer {
    fn has_it(self, facts: &Facts) -> bool {
        match self {
            Shows => true,
            LeavesOut => false,
            ShowsWithoutDetails => !facts.shows_details(),
        }
    }
}

struct Key {
    section: Section,
    /// As it is written before its word.
    name: &'static str,
    footer: Footer,
    /// What it does now; none where it does nothing.
    word: fn(&Facts) -> Option<&'static str>,
}

const fn key(
    section: Section,
    name: &'static str,
    footer: Footer,
    word: fn(&Facts) -> Option<&'static str>,
) -> Key {
    Key {
        section,
        name,
        footer,
        word,
    }
}

/// In the order they stand in, on the page and in the footer.
static KEYS: [Key; 22] = [
    key(Section::Profile, "enter", Shows, |facts| {
        match facts.rows.absent_selected() {
            Some(kind) if facts.seen.is_missing(kind) => Some("install"),
            Some(_) => Some("start"),
            None => facts
                .rows
                .current()
                .map(|_| installs(facts).unwrap_or("open")),
        }
    }),
    key(Section::Profile, "u", Shows, |facts| {
        if facts.rows.is_told_here() {
            return Some("stop using here");
        }
        facts.rows.can_be_used_here().then_some("use here")
    }),
    key(Section::Profile, "h", Shows, |facts| {
        let profile = facts.rows.current()?;
        has_history(profile.agent).then_some("history")
    }),
    key(Section::Profile, "i", ShowsWithoutDetails, |facts| {
        facts.rows.current().map(|_| "details")
    }),
    key(Section::Profile, "r", LeavesOut, |facts| {
        facts.rows.current().map(|_| "rename")
    }),
    key(Section::Profile, "l", LeavesOut, |facts| {
        if let Some(installs) = installs(facts) {
            return Some(installs);
        }
        match kept(facts)?.identity.signed_in() {
            true => Some("sign out"),
            false => Some("sign in"),
        }
    }),
    key(Section::Profile, "v", LeavesOut, |facts| {
        kept(facts)?.agent.agent().is_managed().then_some("update")
    }),
    key(Section::Profile, "d", LeavesOut, |facts| {
        kept(facts)?.agent.agent().is_managed().then_some("doctor")
    }),
    key(Section::Profile, "x", LeavesOut, |facts| {
        kept(facts)?.kind.can_be_removed().then_some("remove")
    }),
    key(Section::Envai, "e", Shows, |facts| {
        match (&facts.seen.installed, &facts.seen.newer) {
            (Some(_), _) => Some("restart envai"),
            (None, Some(_)) => Some("upgrade envai"),
            (None, None) => None,
        }
    }),
    key(Section::Envai, "p", Shows, |facts| {
        let newer = facts.seen.codeglance_newer();
        newer.map(|_| "upgrade codeglance")
    }),
    key(Section::Envai, "n", LeavesOut, |_| Some("new")),
    key(Section::Envai, "o", LeavesOut, |_| Some("own login")),
    key(Section::Screens, "t", LeavesOut, |_| Some("board")),
    key(Section::Screens, "!", LeavesOut, |_| Some("quarantine")),
    key(Section::Screens, "L", LeavesOut, |_| Some("limits")),
    key(Section::Screens, "R", LeavesOut, |_| Some("rooms")),
    key(Section::Screens, ",", Shows, |_| Some("settings")),
    key(Section::Screens, "?", Shows, |_| Some("all keys")),
    key(Section::Envai, "↑↓←→ k j", LeavesOut, |_| {
        Some("move")
    }),
    key(Section::Envai, "pgup pgdn", LeavesOut, |_| {
        Some("scroll details")
    }),
    key(Section::Envai, "q", Shows, |_| Some("quit")),
];

/// What a key that would start the selected profile's agent does instead
/// where this computer does not have it.
fn installs(facts: &Facts) -> Option<&'static str> {
    let profile = facts.rows.current()?;
    facts.lacks_agent_of(profile).then_some("install")
}

/// The selected profile, unless it is the usual one of its agent, whose login
/// and place are not envai's to change.
fn kept<'a>(facts: &Facts<'a>) -> Option<&'a Profile> {
    facts
        .rows
        .current()
        .filter(|profile| profile.kind != Kind::Usual)
}

fn said(facts: &Facts, wanted: impl Fn(&Key) -> bool) -> Vec<(Section, Pair<'static>)> {
    let wanted = KEYS.iter().filter(|key| wanted(key));
    wanted
        .filter_map(|key| Some((key.section, (key.name, (key.word)(facts)?))))
        .collect()
}

/// The keys the footer has room for: the main ones, and what is offered now.
pub(super) fn in_the_footer(facts: &Facts) -> Vec<(Section, Pair<'static>)> {
    said(facts, |key| key.footer.has_it(facts))
}

/// The key that is called `word` now, for a skin that tells of it beside what
/// it is about.
pub(super) fn called(word: &str, facts: &Facts) -> Option<&'static str> {
    let mut keys = KEYS.iter();
    let key = keys.find(|key| (key.word)(facts) == Some(word))?;
    Some(key.name)
}

/// All that do something now, of one section.
pub(super) fn of(section: Section, facts: &Facts) -> Vec<Pair<'static>> {
    let all = said(facts, |key| key.section == section);
    all.into_iter().map(|(_, pair)| pair).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use ratatui::crossterm::event::KeyCode::{self, *};

    use super::*;
    use crate::core::agent::AgentKind;
    use crate::ui::dashboard::skin::drawn::board;
    use crate::ui::dashboard::{Dashboard, Depth, Mode, SKINS};

    fn on(name: &str, row: Option<usize>, lacking: &[AgentKind]) -> Dashboard {
        let mut board = board(name, SKINS[0], Depth::None);
        board.rows.selected = row.unwrap_or(board.rows.selected);
        board.seen.missing.extend(lacking);
        board
    }

    /// Every kind of row there is, and everything that is offered at times.
    fn every_board() -> Vec<Dashboard> {
        let all = [AgentKind::Codex, AgentKind::Antigravity];
        let mut boards: Vec<_> = [
            "browse",
            "usual",
            "codex",
            "antigravity",
            "never-started",
            "no-profiles",
            "news",
            "restart",
            "not-signed-in",
        ]
        .map(|name| on(name, None, &[]))
        .into();
        boards.push(on("never-started", Some(3), &[]));
        boards.push(on("codex", None, &all));
        let mut usual = on("codex", None, &all);
        usual.rows.profiles[2].kind = Kind::Usual;
        boards.push(usual);
        boards.push(on("not-signed-in", Some(2), &[]));
        boards
    }

    /// Whether the key does anything on the main screen of `board`.
    fn answers(mut board: Dashboard, key: KeyCode) -> bool {
        board.message = None;
        let stood = (board.rows.selected, board.rows.scroll.get());
        let acts = board.press(key).is_some() || board.message.is_some();
        let stands = (board.rows.selected, board.rows.scroll.get());
        acts || board.mode != Mode::Browse || stood != stands
    }

    fn codes(name: &str) -> Vec<KeyCode> {
        name.split(' ')
            .flat_map(|name| match name {
                "enter" => vec![Enter],
                "pgup" => vec![PageUp],
                "pgdn" => vec![PageDown],
                "↑↓←→" => vec![Up, Down, Left, Right],
                one => one.chars().map(Char).collect(),
            })
            .collect()
    }

    fn on_the_page(board: &Dashboard) -> Vec<Pair<'static>> {
        let facts = Facts::of(board);
        Section::ALL.iter().flat_map(|s| of(*s, &facts)).collect()
    }

    /// A key added to `press`, `profile_keys` or `absent` fails here until
    /// the list has it, and one of the list that does nothing fails too.
    #[test]
    fn the_page_has_every_key_the_main_screen_answers_and_no_other() {
        let named = [
            Enter, Esc, Up, Down, Left, Right, PageUp, PageDown, Home, End, Tab, BackTab,
            Backspace, Delete, Insert,
        ];
        let every: Vec<_> = (' '..='~').map(Char).chain(named).collect();
        let count = every_board().len();
        let mut met = BTreeSet::new();
        for n in 0..count {
            let again = || every_board().swap_remove(n);
            let page = on_the_page(&again());
            let listed: Vec<_> = page.iter().flat_map(|(name, _)| codes(name)).collect();
            for key in &every {
                if answers(again(), *key) {
                    assert!(
                        listed.contains(key),
                        "board {n}: {key:?} is not on the page"
                    );
                }
            }
            for (name, word) in page {
                met.insert(name);
                let moves = ["move", "scroll details"].contains(&word);
                let does = codes(name).iter().any(|key| answers(again(), *key));
                assert!(does || moves, "board {n}: {name} {word} does nothing");
            }
        }
        assert_eq!(met.len(), KEYS.len(), "each was on a page once: {met:?}");
    }

    #[test]
    fn a_key_is_found_by_its_word_only_while_it_has_it() {
        let of = |board: &Dashboard, word| called(word, &Facts::of(board));
        let board = on("browse", None, &[]);
        assert_eq!(of(&board, "new"), Some("n"));
        assert_eq!(of(&board, "rooms"), Some("R"));
        assert_eq!(of(&board, "upgrade envai"), None);
        assert_eq!(of(&on("news", None, &[]), "upgrade envai"), Some("e"));
    }

    fn footer(board: &Dashboard) -> Vec<Pair<'static>> {
        let keys = in_the_footer(&Facts::of(board));
        keys.into_iter().map(|(_, pair)| pair).collect()
    }

    #[test]
    fn the_footer_has_five_main_keys_at_most_and_what_is_offered() {
        for board in every_board() {
            let page = on_the_page(&board);
            let footer = footer(&board);
            assert!(footer.iter().all(|pair| page.contains(pair)), "{footer:?}");
            let offered = |name: &str| ["e", "p"].contains(&name);
            let main = footer.iter().filter(|(name, _)| !offered(name));
            let main: Vec<_> = main.filter(|(name, _)| *name != "?").collect();
            assert!(main.len() <= 5, "{main:?}");
            for (name, word) in page.iter().filter(|(name, _)| offered(name)) {
                assert!(footer.contains(&(name, word)), "{name} is offered");
            }
        }
        let names = |board: Dashboard| -> String {
            let said = footer(&board)
                .into_iter()
                .map(|(k, word)| format!("{k} {word}"));
            said.collect::<Vec<_>>().join(" · ")
        };
        assert_eq!(
            names(on("browse", None, &[])),
            "enter open · u stop using here · h history · , settings · ? all keys · q quit"
        );
        assert_eq!(
            names(on("usual", None, &[])),
            "enter open · u use here · h history · , settings · ? all keys · q quit"
        );
        assert_eq!(
            names(on("antigravity", None, &[])),
            "enter open · u use here · , settings · ? all keys · q quit"
        );
        assert_eq!(
            names(on("no-profiles", None, &[])),
            ", settings · ? all keys · q quit"
        );
        assert_eq!(
            names(on("never-started", None, &[])),
            "enter start · , settings · ? all keys · q quit"
        );
        assert_eq!(
            names(on("never-started", Some(3), &[])),
            "enter install · , settings · ? all keys · q quit"
        );
        assert!(names(on("news", None, &[])).contains("e upgrade envai · p upgrade codeglance"));
        assert!(names(on("restart", None, &[])).contains("e restart envai"));
        let lacking = names(on("codex", None, &[AgentKind::Codex]));
        assert!(lacking.starts_with("enter install · "), "{lacking}");
    }

    #[test]
    fn the_details_key_is_in_the_footer_where_the_screen_has_no_details() {
        for skin in crate::ui::dashboard::skin::drawn::every_skin() {
            let has_details = skin.arrangement.shows_details();
            let of = |name| footer(&board(name, skin, Depth::None));
            let told = |keys: &[Pair]| keys.contains(&("i", "details"));
            assert_eq!(told(&of("browse")), !has_details, "{skin:?}");
            assert!(!told(&of("never-started")), "{skin:?}: it has no page");
            let page = on_the_page(&board("browse", skin, Depth::None));
            assert!(told(&page), "{skin:?}");
        }
    }
}
