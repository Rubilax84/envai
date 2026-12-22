//! The conversations a profile had, to go on with one.

use std::path::Path;
use std::time::SystemTime;

use ratatui::Frame;
use ratatui::crossterm::event::KeyCode;
use ratatui::layout::Rect;
use ratatui::style::{Color, Stylize};
use ratatui::text::{Line, Span};

use super::next::{Facts, Next};
use super::panel::{Panel, bar};
use super::skin::Look;
use super::view::tail;
use super::{Action, Mode};
use crate::core::fsutil::tilde;
use crate::core::sessions::Session;
use crate::core::talks::{HISTORY, Talk, recent};
use crate::ui::ago::{short, since};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Talks {
    list: Vec<Known>,
    selected: usize,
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
        (!list.is_empty()).then_some(Self { list, selected: 0 })
    }

    fn press(mut self, key: KeyCode) -> Told {
        match key {
            KeyCode::Esc | KeyCode::Char('q') => return Told::Dropped,
            KeyCode::Enter => {
                let known = &self.list[self.selected];
                return match known.state {
                    State::Closed => Told::Chosen(known.talk.clone()),
                    State::Open => Told::Not(self, "It is open already, in another window"),
                    State::Stranded => Told::Not(self, "The folder it was in is gone"),
                };
            }
            KeyCode::Up | KeyCode::Char('k') => self.selected = self.selected.saturating_sub(1),
            KeyCode::Down | KeyCode::Char('j') => {
                self.selected = (self.selected + 1).min(self.list.len() - 1);
            }
            _ => {}
        }
        Told::Going(self)
    }

    pub(super) fn draw(&self, around: &Around, frame: &mut Frame, body: Rect) {
        let panel = Panel {
            title: format!(" Conversations of {} ", around.name),
            colour: around.colour,
            paint: &around.look.paint,
            width: WIDTH,
            head: self.heading(around),
            each: 2,
            rows: self.list.len(),
            selected: self.selected,
        };
        let tagged = self.list.iter().any(|known| known.state != State::Closed);
        let names = self
            .list
            .iter()
            .map(|known| name(&known.talk.folder, around.home));
        let widest = names.map(|name| name.chars().count()).max().unwrap_or(0);
        panel.draw(frame, body, |n, width| {
            let place = widest.min(PLACE).min(width / 3);
            // A blank line after each, so the rows do not run together.
            vec![
                self.row(n, around, width, Columns { place, tagged }),
                Line::default(),
            ]
        });
    }

    /// Where the selected one was, when, and whether it can be gone on with:
    /// said once, above the list, and not on every row.
    fn heading(&self, around: &Around) -> Vec<Line<'static>> {
        let paint = &around.look.paint;
        let Known { talk, state } = &self.list[self.selected];
        let place = tilde(&talk.folder, around.home);
        let state = match state {
            State::Closed => Span::raw(""),
            State::Open => "  open now, in another window".fg(paint.moss()),
            State::Stranded => "  the folder is gone".fg(paint.straw()),
        };
        let at = format!(" {} of {}  ", self.selected + 1, self.list.len());
        let when = format!("  {} ago", since(talk.when, around.now));
        let room = usize::from(WIDTH).saturating_sub(at.chars().count() + when.chars().count());
        let place = tail(&place, room.saturating_sub(BORDERS + state.width()));
        vec![
            Line::from(vec![
                at.fg(paint.label()),
                place.into(),
                when.fg(paint.label()),
                state,
            ]),
            Line::default(),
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
        let place = format!("{place:<0$}", columns.place);
        let bar = bar(selected, around.colour, around.look);
        let taken = bar.width() + age.chars().count() + GAP + columns.place + tag.width();
        let room = width.saturating_sub(taken + SCROLLBAR);
        let title = format!("{:<room$}", head(&talk.title, room));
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
/// The last column, where a scrollbar may stand.
const SCROLLBAR: usize = 1;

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
    let next = match talks.press(key) {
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

/// The beginning of a title says more than its end.
pub(super) fn head(text: &str, width: usize) -> String {
    match text.chars().count() > width {
        true => text
            .chars()
            .take(width.saturating_sub(1))
            .chain(['…'])
            .collect(),
        false => text.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::name;
    use std::path::Path;

    #[test]
    fn a_folder_is_named_by_its_last_part() {
        let home = Path::new("/Users/a");
        assert_eq!(name(Path::new("/Users/a/work/app"), home), "app");
        assert_eq!(name(Path::new("/srv/data"), home), "data");
        assert_eq!(name(home, home), "~", "the home stays itself");
        assert_eq!(name(Path::new("/"), home), "/", "and so does the root");
    }
}
