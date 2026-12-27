//! `envai room`: open a room, start its agents, watch it, speak in it, and
//! the MCP server the agents reach it through.

use std::io::{self, BufReader, IsTerminal};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, SystemTime};

use anyhow::{Result, bail};
use clap::Subcommand;
use console::measure_text_width;

use super::app::App;
use super::ask;
use super::{room_review, room_start};
use crate::core::agent::AgentKind;
use crate::core::paths::Paths;
use crate::core::room::chain::{self, Chain};
use crate::core::room::entry::{Entry, Member, Setup, checked_turn_limit, default_turn_limit};
use crate::core::room::floor::{self, Voice};
use crate::core::room::guest::Guest;
use crate::core::room::list::{List, RoomSummary};
use crate::core::room::mcp;
use crate::core::room::quote::quoted;
use crate::core::room::store::{Room, Rooms};
use crate::core::room::tail::Tail;
use crate::core::room::turns::{State, state};
use crate::core::room::view;
use crate::core::text::{printable, printable_text};
use crate::ui::ago;
use crate::ui::dashboard::fit_words;
use crate::ui::wrapped::marked;

/// How often a watched room is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(500);

fn parse_limit(value: &str) -> Result<u32, &'static str> {
    checked_turn_limit(value.parse().unwrap_or_default())
}

#[derive(Subcommand)]
pub enum RoomVerb {
    /// List rooms with their latest activity, open rooms first (R in the dashboard)
    List,
    /// Open a room on a topic, for agents that speak in turns
    ///
    /// Without --member the room has Claude, Codex and Antigravity, in that
    /// order. The first remaining member writes the summary.
    Open {
        name: String,
        /// What the members discuss
        #[arg(long)]
        topic: String,
        /// A member as NAME=AGENT (claude, codex or agy), in speaking order
        #[arg(long = "member", value_name = "NAME=AGENT")]
        members: Vec<String>,
        /// How many rounds at most, if they do not all agree sooner
        #[arg(long, default_value_t = 6)]
        rounds: u32,
        /// Minutes per turn (1 to 20). A member over the limit is dropped and the room goes on
        #[arg(long, value_name = "MINUTES", default_value_t = default_turn_limit(),
              value_parser = parse_limit, allow_negative_numbers = true)]
        turn_limit: u32,
    },
    /// Start each remaining member's agent in this folder, read-only, and show the
    /// room until it closes
    ///
    /// A member whose usage limit is spent is left out of the room and the
    /// others go on; where too few are left, nobody is started.
    Start {
        name: String,
        /// Override the room's own limit for this run (1 to 20 minutes).
        /// Omit to use the room's limit. A member over it is dropped and the room goes on
        #[arg(long, value_name = "MINUTES", value_parser = parse_limit,
              allow_negative_numbers = true)]
        turn_limit: Option<u32>,
    },
    /// Show what was said in a room
    Show {
        name: String,
        /// Keep showing what is said until the room closes
        #[arg(long, short)]
        follow: bool,
    },
    /// Say something in a room yourself; it takes no member's turn
    ///
    /// Said without a terminal, as when an agent runs it, it is marked as a
    /// program's words, not yours.
    Say { name: String, text: String },
    /// Reopen a finished room as a review, for a new fact about what it decided
    ///
    /// Makes a new room, with the members, rounds and turn limit of the last
    /// one: NAME.2, then NAME.3. The earlier rooms stay as they are.
    Reopen {
        /// The room, or any review of it
        name: String,
        /// What is new since the decision and matters to it
        #[arg(long, value_name = "TEXT")]
        fact: String,
        /// What the person asked for; needed without a terminal, as when an
        /// agent runs it
        #[arg(long, value_name = "TEXT")]
        asked: Option<String>,
    },
    /// Print the decision that holds now, of a room and its reviews
    Decision {
        /// The room, or any review of it
        name: String,
    },
    /// The MCP server an agent reaches the rooms through
    #[command(hide = true)]
    Serve {
        /// The folder the rooms are in, by default envai's own
        #[arg(long)]
        dir: Option<PathBuf>,
        /// The one member this server may join as, by default whichever the
        /// agent names
        #[arg(long = "as", value_name = "MEMBER")]
        only: Option<String>,
    },
}

/// Where the rooms are, by envai's own settings.
pub fn rooms_of(paths: &Paths) -> Rooms {
    Rooms::at(paths.rooms_dir())
}

pub fn run(app: &App, verb: RoomVerb) -> Result<()> {
    let rooms = rooms_of(&app.paths);
    match verb {
        RoomVerb::List => list(&rooms),
        RoomVerb::Open {
            name,
            topic,
            members,
            rounds,
            turn_limit,
        } => open(&rooms, &name, topic, &members, rounds, turn_limit),
        RoomVerb::Start { name, turn_limit } => {
            let mut room = rooms.room(&name)?;
            // An override belongs to this run only. The timer, invitations
            // and header all use the same effective limit.
            if let Some(limit) = turn_limit {
                room.setup.turn_limit = limit;
            }
            room_start::run(app, &rooms, &room)
        }
        RoomVerb::Show { name, follow } => show(&rooms, &rooms.room(&name)?, follow),
        RoomVerb::Say { name, text } => {
            let said = floor::interject(&rooms.room(&name)?, voice(), &text)?;
            println!("Said in {name} as #{}, by {}", said.id, said.from);
            Ok(())
        }
        RoomVerb::Reopen { name, fact, asked } => {
            room_review::reopen(&rooms, &name, voice(), fact, asked)
        }
        RoomVerb::Decision { name } => room_review::decision(&rooms, &name),
        RoomVerb::Serve { dir, only } => serve(dir.map_or(rooms, Rooms::at), only),
    }
}

fn list(rooms: &Rooms) -> Result<()> {
    let mut rows = List::default().scan(rooms, None, None)?.rows;
    if rows.is_empty() {
        eprintln!("No rooms yet: open one with envai room open");
    }
    rows.sort_by_key(RoomSummary::order);
    let now = SystemTime::now();
    let width = terminal_width().unwrap_or(80);
    for row in rows {
        println!("{}", list_line(&row, now, width));
    }
    Ok(())
}

/// How wide the terminal is; nothing where what is printed goes elsewhere.
fn terminal_width() -> Option<usize> {
    if !io::stdout().is_terminal() {
        return None;
    }
    let size = ratatui::crossterm::terminal::size();
    Some(size.map_or(80, |(width, _)| usize::from(width)))
}

/// What was said, as it is printed: broken to the terminal by envai, so that
/// no row of it begins without its mark.
pub fn shown(said: &str) -> String {
    let said = printable_text(said);
    match terminal_width() {
        Some(width) => marked(&said, width),
        None => said,
    }
}

fn list_line(row: &RoomSummary, now: SystemTime, width: usize) -> String {
    let details = match &row.details {
        Ok(details) => details,
        Err(error) => return fit_words(&format!("{}  unreadable · {error}", row.name), width),
    };
    let state = format!("{}  {}", row.name, details.status());
    let last = ago::last_message(details.moved_at(), now);
    let time = format!("{} min a turn  {last}", details.turn_limit);
    let names = details.members_with_status().collect::<Vec<_>>().join(", ");
    let topic = details.topic.trim();
    let full = format!("{state}  {names}  {time}  {topic}");
    if measure_text_width(&full) <= width && topic != "…" {
        return full.trim_end().to_owned();
    }

    // Omit the entire roster before shortening the topic.
    let fields = format!("{state}  {time}");
    let left = width.saturating_sub(measure_text_width(&fields) + 2);
    let topic = fit_words(topic, left);
    if topic.is_empty() || topic == "…" {
        return fit_words(&fields, width);
    }
    format!("{fields}  {topic}")
}

/// The person speaks at a terminal. An agent that runs envai has none, and
/// its words are not to pass for the person's.
fn voice() -> Voice {
    match ask::at_terminal() {
        true => Voice::Person,
        false => Voice::Program,
    }
}

/// Serves one agent on standard input and output; nothing else is printed.
pub fn serve(rooms: Rooms, only: Option<String>) -> Result<()> {
    let mut guest = Guest::serving(rooms, only);
    mcp::serve(
        &mut guest,
        BufReader::new(io::stdin().lock()),
        io::stdout().lock(),
    )
}

fn open(
    rooms: &Rooms,
    name: &str,
    topic: String,
    members: &[String],
    rounds: u32,
    turn_limit: u32,
) -> Result<()> {
    let members = match members.is_empty() {
        true => usual_members(),
        false => members.iter().map(|m| member(m)).collect::<Result<_>>()?,
    };
    let setup = Setup {
        topic,
        members,
        rounds,
        turn_limit,
        review: None,
    };
    let room = chain::open(rooms, name, setup)?;
    let names: Vec<String> = room
        .setup
        .members
        .iter()
        .map(|m| format!("{} ({})", m.name, m.agent.agent().command()))
        .collect();
    let rounds = match rounds {
        1 => "1 round".to_owned(),
        n => format!("{n} rounds"),
    };
    println!(
        "Opened {name} with {}, {rounds} at most, {turn_limit} min a turn.\nStart its agents here: envai room start {name}",
        names.join(", ")
    );
    Ok(())
}

fn usual_members() -> Vec<Member> {
    AgentKind::ALL
        .into_iter()
        .map(|agent| Member {
            name: agent.agent().title().replace(' ', ""),
            agent,
        })
        .collect()
}

/// `NAME=AGENT`.
fn member(said: &str) -> Result<Member> {
    let Some((name, agent)) = said.split_once('=') else {
        bail!("a member is NAME=AGENT, as Codex=codex, not '{said}'")
    };
    Ok(Member {
        name: name.trim().into(),
        agent: agent.trim().parse()?,
    })
}

fn show(rooms: &Rooms, room: &Room, follow: bool) -> Result<()> {
    let mut shown = Shown::default();
    loop {
        let over = shown.more(room)?.awaited().is_none();
        if over {
            reviewed(rooms, room);
        }
        if over || !follow {
            return Ok(());
        }
        thread::sleep(LOOK_EVERY);
    }
}

/// Names the review of a room that is over. Where the reviews do not fit
/// together, that is said: what was shown may not hold any more.
fn reviewed(rooms: &Rooms, room: &Room) {
    match Chain::of(rooms, &room.name) {
        Ok(chain) => {
            if let Some(next) = chain.after(room) {
                let next = &next.name;
                println!("— reviewed in {next}: envai room show {next}");
            }
        }
        Err(error) => {
            let error = printable(&format!("{error:#}"));
            println!("— cannot tell whether it was reviewed: {error}");
        }
    }
}

/// What of a room the terminal has been shown.
#[derive(Default)]
pub struct Shown {
    tail: Tail,
    seen: u64,
    status: String,
    topic: bool,
}

impl Shown {
    /// Show and time the same snapshot, even if a post arrives while printing.
    pub fn more(&mut self, room: &Room) -> Result<State> {
        if !self.topic {
            println!(
                "Room {} · {} min a turn:\n{}\n",
                room.name,
                room.setup.turn_limit,
                shown(&quoted(&room.setup.topic))
            );
            self.topic = true;
        }
        self.tail.refresh(room)?;
        let entries = &self.tail.entries;
        let new: Vec<Entry> = entries
            .iter()
            .filter(|e| e.id > self.seen)
            .cloned()
            .collect();
        if let Some(last) = new.last() {
            self.seen = last.id;
            println!("{}\n", shown(&view::entries(&room.setup, &new)));
        }
        let now = state(&room.setup, entries);
        let status = view::status(&room.setup, &now, entries);
        if status != self.status {
            println!("— {status}");
            self.status = status;
        }
        Ok(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn room_list_prioritizes_the_topic_over_the_whole_roster() {
        let dir = tempfile::tempdir().unwrap();
        let rooms = Rooms::at(dir.path().into());
        let topic = "Choose a name for the command that searches our discussion history";
        let setup = Setup {
            topic: topic.into(),
            members: usual_members(),
            ..crate::core::room::list::setup()
        };
        rooms.open_new("t1", setup).unwrap();
        let mut row = List::default()
            .scan(&rooms, None, None)
            .unwrap()
            .rows
            .pop()
            .unwrap();
        let now = SystemTime::UNIX_EPOCH;
        let narrow = list_line(&row, now, 80);
        assert!(narrow.ends_with("  Choose a name for…"), "{narrow}");
        assert!(!narrow.contains("Codex") && measure_text_width(&narrow) <= 80);
        let wide = list_line(&row, now, 200);
        assert!(
            wide.contains("Claude, Codex, Antigravity") && wide.ends_with(topic),
            "{wide}"
        );
        row.details.as_mut().unwrap().topic = "Choose a name".into();
        assert!(list_line(&row, now, 80).ends_with("Choose a name"));
        row.details.as_mut().unwrap().topic = "unbreakable".repeat(10);
        assert!(list_line(&row, now, 80).ends_with("no messages"));
    }

    #[test]
    fn a_member_is_read_from_name_and_agent() {
        let read = member("Кодекс=codex").unwrap();
        assert_eq!(
            (read.name.as_str(), read.agent),
            ("Кодекс", AgentKind::Codex)
        );
        assert_eq!(member("A = agy").unwrap().agent, AgentKind::Antigravity);
        assert!(member("Кодекс").is_err());
        assert!(member("x=gpt").is_err());
    }

    #[test]
    fn the_usual_members_are_the_three_agents_in_order() {
        let names: Vec<(String, AgentKind)> = usual_members()
            .into_iter()
            .map(|m| (m.name, m.agent))
            .collect();
        assert_eq!(names.len(), 3);
        assert_eq!(names[0].1, AgentKind::Claude);
        assert_eq!(names[2].1, AgentKind::Antigravity);
        assert!(names.iter().all(|(name, _)| !name.contains(' ')));
    }

    #[test]
    fn showing_and_timing_share_the_tail() {
        use crate::core::room::{list::setup, tail::BYTES};
        let dir = tempfile::tempdir().unwrap();
        let room = Rooms::at(dir.path().into()).open_new("r", setup()).unwrap();
        floor::interject(&room, Voice::Person, "first").unwrap();
        let mut shown = Shown::default();
        shown.more(&room).unwrap();
        let first = room.mark();
        floor::interject(&room, Voice::Person, "second").unwrap();
        BYTES.set(0);
        shown.more(&room).unwrap();
        shown.more(&room).unwrap();
        assert_eq!(BYTES.get() as u64, room.mark() - first);
    }
}
