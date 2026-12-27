//! The conversations a profile had, to go on with one.

use std::cell::Cell;
use std::path::Path;
use std::time::SystemTime;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use super::finding::{self, Finding};
use super::fit::{cells, head, padded, tail};
use super::next::{Facts, Next};
use super::panel::{Panel, bar, inner_width};
use super::skin::Look;
use super::{Action, Mode};
use crate::core::fsutil::tilde;
use crate::core::sessions::Session;
use crate::core::talks::{HISTORY, Talk, recent};
use crate::core::text::printable;
use crate::ui::ago::{short, since};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Talks {
    list: Vec<Known>,
    /// Its place among all of them, found or not.
    selected: usize,
    finding: Option<Finding>,
    /// As many as there was room for when it was last drawn.
    page: Cell<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Known {
    talk: Talk,
    state: State,
}

/// Can it be gone on with?
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Closed,
    Open,
    /// Its folder is not there any more.
    Stranded,
}

/// What a key came to.
enum Told {
    Going(Talks),
    Chosen(Talk),
    /// The chosen one cannot be gone on with, and why.
    Not(Talks, &'static str),
    Dropped,
}

impl Talks {
    /// None where there were none.
    fn of(talks: Vec<Talk>, live: &[Session]) -> Option<Self> {
        let state = |talk: &Talk| match live.iter().any(|session| session.id == talk.id) {
            true => State::Open,
            false if talk.folder.is_dir() => State::Closed,
            false => State::Stranded,
        };
        let known = |talk| Known {
            state: state(&talk),
            talk,
        };
        let list: Vec<_> = talks.into_iter().map(known).collect();
        (!list.is_empty()).then_some(Self {
            list,
            selected: 0,
            finding: None,
            page: Cell::new(1),
        })
    }

    /// While something is typed: whether any has it.
    pub(super) fn finds(&self, home: &Path) -> Option<bool> {
        self.finding.as_ref()?;
        Some(!self.found(home).is_empty())
    }

    /// The places of those that have what is typed; all where nothing is.
    fn found(&self, home: &Path) -> Vec<usize> {
        let has_it = |known: &Known| {
            let place = tilde(&known.talk.folder, home);
            let finding = self.finding.as_ref();
            finding.is_none_or(|finding| finding.is_in(&[&known.talk.title, &place]))
        };
        let all = self.list.iter().enumerate();
        all.filter(|(_, known)| has_it(known))
            .map(|(n, _)| n)
            .collect()
    }

    fn press(mut self, key: KeyCode, home: &Path) -> Told {
        if key == KeyCode::Enter {
            return self.choose(home);
        }
        if let Some(finding) = &mut self.finding {
            match key {
                KeyCode::Esc => self.finding = None,
                KeyCode::Char(_) | KeyCode::Backspace => {
                    finding.type_in(key);
                    let found = self.found(home);
                    if !found.contains(&self.selected) {
                        self.selected = found.first().copied().unwrap_or(self.selected);
                    }
                }
                _ => self.go(key, home),
            }
            return Told::Going(self);
        }
        match key {
            KeyCode::Esc | KeyCode::Char('q') => return Told::Dropped,
            KeyCode::Char(finding::KEY) => self.finding = Some(Finding::default()),
            KeyCode::Char('k') => self.go(KeyCode::Up, home),
            KeyCode::Char('j') => self.go(KeyCode::Down, home),
            _ => self.go(key, home),
        }
        Told::Going(self)
    }

    fn choose(self, home: &Path) -> Told {
        if !self.found(home).contains(&self.selected) {
            return Told::Going(self);
        }
        let known = &self.list[self.selected];
        match known.state {
            State::Closed => Told::Chosen(known.talk.clone()),
            State::Open => Told::Not(self, "It is open already, in another window"),
            State::Stranded => Told::Not(self, "The folder it was in is gone"),
        }
    }

    /// Along those in sight; any other key moves nothing.
    fn go(&mut self, key: KeyCode, home: &Path) {
        let found = self.found(home);
        let at = found.iter().position(|n| *n == self.selected).unwrap_or(0);
        let to = match key {
            KeyCode::Up => at.saturating_sub(1),
            KeyCode::Down => at + 1,
            KeyCode::PageUp => at.saturating_sub(self.page.get()),
            KeyCode::PageDown => at + self.page.get(),
            KeyCode::Home => 0,
            KeyCode::End => usize::MAX,
            _ => return,
        };
        let to = to.min(found.len().saturating_sub(1));
        self.selected = found.get(to).copied().unwrap_or(self.selected);
    }

    pub(super) fn draw(&self, around: &Around, frame: &mut Frame, body: Rect) {
        let found = self.found(around.home);
        let at = found.iter().position(|n| *n == self.selected);
        let width = inner_width(body, WIDTH);
        let head = self.heading(around, at, found.len(), width);
        // By all of them, so that nothing moves while one types.
        let room = usize::from(body.height).saturating_sub(BORDERS + head.len());
        let each = if self.list.len() * APART <= room {
            APART
        } else {
            1
        };
        self.page.set((room / each).max(1));
        let panel = Panel {
            title: format!(" Conversations of {} ", around.name),
            colour: around.colour,
            paint: &around.look.paint,
            width: WIDTH,
            head,
            rows: found.len(),
            keeps: (self.list.len() * each) as u16,
            selected: at.unwrap_or(0),
        };
        let tagged = self.list.iter().any(|known| known.state != State::Closed);
        let names = self
            .list
            .iter()
            .map(|known| name(&known.talk.folder, around.home));
        let widest = names.map(|name| cells(&name)).max().unwrap_or(0);
        panel.draw(frame, body, |n, width| {
            let place = widest.min(PLACE).min(width / 3);
            let row = self.row(found[n], around, width, Columns { place, tagged });
            // With air between them where all have room for it.
            let mut lines = vec![row];
            lines.resize(each, Line::default());
            lines
        });
    }

    /// Where the selected one was, when, and whether it can be gone on with:
    /// said once, above the list, and not on every row. Under that, what is
    /// typed to find one.
    fn heading(
        &self,
        around: &Around,
        at: Option<usize>,
        found: usize,
        width: usize,
    ) -> Vec<Line<'static>> {
        let paint = &around.look.paint;
        let typed = self.finding.as_ref().map_or_else(Line::default, |finding| {
            let room = width.saturating_sub(FIND.len() + 1);
            Line::from(vec![
                FIND.fg(paint.label()),
                tail(&printable(finding.text()), room).bold(),
                "▏".fg(around.colour),
            ])
        });
        let Some(at) = at else {
            let none = format!(" None of the newest {} has all of that", self.list.len());
            return vec![Line::from(none.fg(paint.straw())), typed];
        };
        let Known { talk, state } = &self.list[self.selected];
        let place = tilde(&talk.folder, around.home);
        let state = match state {
            State::Closed => Span::raw(""),
            State::Open => "  open now, in another window".fg(paint.moss()),
            State::Stranded => "  the folder is gone".fg(paint.straw()),
        };
        let at = format!(" {} of {found}  ", at + 1);
        let when = format!("  {} ago", since(talk.when, around.now));
        let taken = cells(&at) + cells(&when) + state.width();
        let place = tail(&place, width.saturating_sub(taken));
        vec![
            Line::from(vec![
                at.fg(paint.label()),
                place.into(),
                when.fg(paint.label()),
                state,
            ]),
            typed,
        ]
    }

    /// One line: how long ago, the title, and the folder's name at the right.
    fn row(&self, n: usize, around: &Around, width: usize, columns: Columns) -> Line<'static> {
        let paint = &around.look.paint;
        let Known { talk, state } = &self.list[n];
        let selected = n == self.selected;
        let age = format!(" {:>AGE$}  ", short(talk.when, around.now));
        let tag = match (columns.tagged, state) {
            (false, _) => Span::raw(""),
            (true, State::Closed) => Span::raw(" ".repeat(TAG)),
            (true, State::Open) => format!("{:>TAG$}", "open").fg(paint.moss()),
            (true, State::Stranded) => format!("{:>TAG$}", "gone").fg(paint.straw()),
        };
        let place = tail(&name(&talk.folder, around.home), columns.place);
        let place = padded(&place, columns.place);
        let bar = bar(selected, around.colour, around.look);
        let taken = bar.width() + age.chars().count() + GAP + columns.place + tag.width();
        let room = width.saturating_sub(taken + SCROLLBAR);
        let title = padded(&head(&talk.title, room), room);
        let title = match selected {
            true => title.bold(),
            false => title.into(),
        };
        let gap = " ".repeat(GAP);
        Line::from(vec![
            bar,
            age.fg(paint.label()),
            title,
            gap.into(),
            place.fg(paint.label()),
            tag,
        ])
    }
}

/// How wide the history panel may grow: a title says more than a folder.
const WIDTH: u16 = 100;
/// The panel's left and right border.
const BORDERS: usize = 2;
/// `59 min`, the widest age.
const AGE: usize = 6;
/// The most a folder's name takes of a row.
const PLACE: usize = 24;
/// `  open`, `  gone`.
const TAG: usize = 6;
const GAP: usize = 2;
/// The last column, where a scrollbar may stand, and the air before it.
const SCROLLBAR: usize = 2;
/// From one row to the next where there is room for air between them.
const APART: usize = 2;
const FIND: &str = " find: ";

/// What every row is drawn to, so the columns stand one under another.
#[derive(Clone, Copy)]
struct Columns {
    /// The folders' column.
    place: usize,
    /// Some row is open or stranded, so all keep room for its word.
    tagged: bool,
}

/// The last part of a folder: the whole of it stands in the heading.
fn name(folder: &Path, home: &Path) -> String {
    let shown = tilde(folder, home);
    match shown.rsplit_once('/') {
        Some((_, last)) if !last.is_empty() => last.into(),
        _ => shown,
    }
}

/// The selected profile's conversations, or word that it had none, or that
/// they are not found yet: Codex's are looked for beside the screen.
pub(super) fn looking_back(facts: &Facts, home: &Path) -> Next {
    let talks = if facts.rows.current().is_some_and(|p| p.agent.is_claude()) {
        recent(home, HISTORY)
    } else if let Some(found) = facts.seen.recent.get(home) {
        found.clone()
    } else {
        let still = "Still looking for its conversations: press h again in a moment";
        return Next::default().shown(Ok(still.into()));
    };
    match Talks::of(talks, facts.seen.running(home)) {
        Some(talks) => Next::to(Mode::Talk(talks)),
        None => Next::default().shown(Ok("It has no conversations to go on with".into())),
    }
}

pub(super) fn talk(facts: &Facts, talks: Talks, key: KeyCode) -> Next {
    let next = match talks.press(key, facts.home) {
        Told::Going(talks) => Next::to(Mode::Talk(talks)),
        Told::Not(talks, why) => Next::to(Mode::Talk(talks)).shown(Err(why.into())),
        Told::Chosen(talk) => match facts.rows.current() {
            Some(profile) => Next::act(Action::Resume(profile.home.clone(), talk)),
            None => Next::default(),
        },
        Told::Dropped => Next::default(),
    };
    next.or_cleared()
}

pub(super) struct Around<'a> {
    pub name: &'a str,
    pub colour: Color,
    pub look: &'a Look,
    pub home: &'a Path,
    pub now: SystemTime,
}

#[cfg(test)]
mod tests {
    use ratatui::crossterm::event::KeyCode::{self, *};
    use std::path::Path;

    use super::name;
    use crate::ui::dashboard::skin::drawn::{board, draw, rows};
    use crate::ui::dashboard::{Action, Dashboard, Depth, Mode, SKINS};

    #[test]
    fn a_folder_is_named_by_its_last_part() {
        let home = Path::new("/Users/a");
        assert_eq!(name(Path::new("/Users/a/work/app"), home), "app");
        assert_eq!(name(Path::new("/srv/data"), home), "data");
        assert_eq!(name(home, home), "~", "the home stays itself");
        assert_eq!(name(Path::new("/"), home), "/", "and so does the root");
    }

    /// One closed in `shop`, one open in `api`, one whose folder is gone.
    fn opened(name: &str) -> Dashboard {
        let mut board = board(name, SKINS[0], Depth::None);
        board.press(Home);
        board
    }

    fn typed(board: &mut Dashboard, text: &str) {
        for key in text.chars().map(Char) {
            assert_eq!(board.press(key), None, "{key:?}");
        }
    }

    fn shown(board: &Dashboard, size: (u16, u16)) -> Vec<String> {
        rows(&draw(board, size))
    }

    const SIZE: (u16, u16) = (110, 30);

    /// The titles in the panel, and the line over them.
    fn listed(board: &Dashboard) -> (Vec<&'static str>, String) {
        let shown = shown(board, SIZE);
        let top = shown
            .iter()
            .position(|row| row.contains("Conversations of"));
        let page = &shown[top.unwrap()..];
        let titles = ["Sort the orders", "Tune the cache", "Try the new layout"];
        let list = page[3..].join("\n");
        let there = titles.into_iter().filter(|title| list.contains(title));
        (there.collect(), page[1].clone())
    }

    fn resumed(board: &mut Dashboard) -> Option<String> {
        match board.press(Enter) {
            Some(Action::Resume(_, talk)) => Some(talk.id),
            None => None,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn typing_leaves_those_that_have_it_in_the_title_or_the_folder() {
        let mut board = opened("talks");
        assert_eq!(listed(&board).0.len(), 3);
        typed(&mut board, "/THE CACHE");
        let (titles, head) = listed(&board);
        assert_eq!(titles, ["Tune the cache"]);
        assert!(
            head.contains("1 of 1") && head.contains("open now"),
            "{head}"
        );
        assert!(shown(&board, SIZE).join("\n").contains("find: THE CACHE▏"));
        assert_eq!(resumed(&mut board), None, "an open one is not gone on with");
        assert!(board.message.as_ref().is_some_and(Result::is_err));

        let mut board = opened("talks");
        typed(&mut board, "/shop");
        assert_eq!(listed(&board).0, ["Sort the orders"]);
        assert_eq!(resumed(&mut board).as_deref(), Some("c1"));
    }

    #[test]
    fn the_selected_one_stays_so_while_what_is_typed_is_in_it() {
        let mut board = opened("talks");
        board.press(Down);
        typed(&mut board, "/t");
        assert!(listed(&board).1.contains("2 of 3"), "all have a t");
        typed(&mut board, "une");
        assert!(listed(&board).1.contains("1 of 1"));
        board.press(Esc);
        assert!(listed(&board).1.contains("2 of 3"), "still the second");
    }

    #[test]
    fn letters_that_are_keys_elsewhere_are_typed_and_the_arrows_still_move() {
        let mut board = opened("talks");
        typed(&mut board, "/qjk/R,L!");
        assert!(shown(&board, SIZE).join("\n").contains("find: qjk/R,L!▏"));
        for _ in 0..8 {
            board.press(Backspace);
        }
        board.press(Backspace);
        typed(&mut board, "t");
        assert_eq!(listed(&board).0.len(), 3);
        let places = [(Down, 2), (End, 3), (Down, 3), (Up, 2), (Home, 1), (Up, 1)];
        for (key, at) in places {
            board.press(key);
            let head = listed(&board).1;
            assert!(head.contains(&format!("{at} of 3")), "{key:?} {head}");
        }
    }

    #[test]
    fn where_nothing_has_it_enter_does_nothing_and_esc_brings_all_back() {
        let mut board = opened("talks");
        board.press(Down);
        typed(&mut board, "/no such");
        let (titles, head) = listed(&board);
        assert!(titles.is_empty());
        assert!(
            head.contains("None of the newest 3 has all of that"),
            "{head}"
        );
        let footer = shown(&board, SIZE).pop().unwrap();
        assert!(footer.contains("esc show all") && !footer.contains("resume"));
        for key in [Enter, Up, Down, PageUp, PageDown, Home, End] {
            assert_eq!(board.press(key), None, "{key:?}");
            assert!(matches!(board.mode, Mode::Talk(_)), "{key:?}");
            assert_eq!(board.message, None, "{key:?} says nothing of one unseen");
        }
        board.press(Esc);
        assert!(
            listed(&board).1.contains("2 of 3"),
            "the same one is selected"
        );
        board.press(Esc);
        assert_eq!(board.mode, Mode::Browse);
    }

    #[test]
    fn the_panel_and_the_air_in_it_stay_while_one_types() {
        for (name, size) in [("talks", SIZE), ("talks-long", (100, 24))] {
            let mut board = opened(name);
            let frame = |board: &Dashboard| {
                let shown = shown(board, size);
                let of = |c| shown.iter().position(|row: &String| row.contains(c));
                (of('╭'), of('╰'))
            };
            let before = frame(&board);
            typed(&mut board, "/no such");
            assert_eq!(frame(&board), before, "{name}");
        }
    }

    #[test]
    fn a_list_that_fits_has_air_between_its_rows_and_a_long_one_has_more_rows() {
        let row_of = |name: &str, size, ages: [&str; 2]| {
            let shown = shown(&opened(name), size);
            ages.map(|age| shown.iter().position(|row| row.contains(age)).unwrap())
        };
        let [first, second] = row_of("talks", SIZE, ["Sort the", "Tune the"]);
        assert_eq!(second - first, 2);
        let ages = ["2\u{a0}h  Try", "3\u{a0}h  Try"];
        let [first, second] = row_of("talks-long", (100, 24), ages);
        assert_eq!(second - first, 1);
    }

    /// On a narrow screen the folder gives way, and what is said after it stays.
    #[test]
    fn the_heading_fits_the_panel_as_it_is_drawn() {
        let folder = format!("/gone/{}orders", "long-name/".repeat(12));
        let when = std::time::SystemTime::now();
        let mut board = opened("talks");
        for (width, at_least) in [(80, 20), (110, 40)] {
            let talk = crate::core::talks::Talk {
                id: "c9".into(),
                folder: folder.clone().into(),
                title: "Sort".into(),
                when,
            };
            board.mode = Mode::Talk(super::Talks::of(vec![talk], &[]).unwrap());
            let shown = shown(&board, (width, 24)).join("\n");
            let head = shown.lines().find(|row| row.contains("1 of 1")).unwrap();
            assert!(head.contains("name/orders  "), "{head}");
            assert!(head.contains(" ago  the folder is gone"), "{head}");
            let place = head.split("…").nth(1).unwrap();
            let place = place.split("  ").next().unwrap();
            assert!(place.len() >= at_least, "no room is wasted: {head}");

            typed(&mut board, &format!("/{}end", "x".repeat(120)));
            let shown = rows(&draw(&board, (width, 24))).join("\n");
            assert!(shown.contains("xend▏"), "{shown}");
        }
    }

    #[test]
    fn a_page_key_goes_on_by_as_many_as_are_in_sight() {
        let mut board = opened("talks-long");
        let at = |board: &Dashboard| -> usize {
            let shown = shown(board, (100, 24)).join("\n");
            let (before, _) = shown.split_once(" of 30 ").unwrap();
            before.rsplit(' ').next().unwrap().parse().unwrap()
        };
        assert_eq!(at(&board), 1);
        board.press(PageDown);
        let page = at(&board) - 1;
        assert!((10..24).contains(&page), "{page}");
        board.press(PageUp);
        assert_eq!(at(&board), 1);
        let press = |board: &mut Dashboard, key: KeyCode| {
            board.press(key);
            at(board)
        };
        assert_eq!(press(&mut board, End), 30);
        assert_eq!(press(&mut board, PageDown), 30);
        assert_eq!(press(&mut board, Home), 1);
    }
}
