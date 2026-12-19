//! `envai room`: open a room, start its agents, watch it, speak in it, and
//! the MCP server the agents reach it through.

use std::io::{self, BufReader};
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

use anyhow::{Result, bail};
use clap::Subcommand;

use super::app::App;
use super::ask;
use super::room_start;
use crate::core::agent::AgentKind;
use crate::core::paths::Paths;
use crate::core::room::entry::{Entry, Member, Setup};
use crate::core::room::floor::{self, Voice};
use crate::core::room::guest::Guest;
use crate::core::room::mcp;
use crate::core::room::store::{Room, Rooms};
use crate::core::room::turns::{State, state};
use crate::core::room::view;
use crate::core::text::printable_text;

/// How often a watched room is looked at.
const LOOK_EVERY: Duration = Duration::from_millis(500);

#[derive(Subcommand)]
pub enum RoomVerb {
    /// Open a room on a topic, for agents that speak in turns
    ///
    /// Without --member the room has Claude, Codex and Antigravity, in that
    /// order. The first member writes the summary.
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
    },
    /// Start every member's agent in this folder, read-only, and show the
    /// room until it closes
    Start {
        name: String,
        /// How many minutes a member may take for a turn before the room is
        /// stopped; what was said is kept
        #[arg(long, value_name = "MINUTES", default_value_t = 10,
              value_parser = clap::value_parser!(u32).range(1..=1440))]
        turn_limit: u32,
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
    /// The MCP server an agent reaches the rooms through
    #[command(hide = true)]
    Serve {
        /// The folder the rooms are in, by default envai's own
        #[arg(long)]
        dir: Option<PathBuf>,
    },
}

/// Where the rooms are, by envai's own settings.
pub fn rooms_of(paths: &Paths) -> Rooms {
    Rooms::at(paths.rooms_dir())
}

pub fn run(app: &App, verb: RoomVerb) -> Result<()> {
    let rooms = rooms_of(&app.paths);
    match verb {
        RoomVerb::Open {
            name,
            topic,
            members,
            rounds,
        } => open(&rooms, &name, topic, &members, rounds),
        RoomVerb::Start { name, turn_limit } => {
            let limit = Duration::from_secs(u64::from(turn_limit) * 60);
            room_start::run(app, &rooms, &rooms.room(&name)?, limit)
        }
        RoomVerb::Show { name, follow } => show(&rooms.room(&name)?, follow),
        RoomVerb::Say { name, text } => {
            let said = floor::interject(&rooms.room(&name)?, voice(), &text)?;
            println!("Said in {name} as #{}, by {}", said.id, said.from);
            Ok(())
        }
        RoomVerb::Serve { dir } => serve(dir.map_or(rooms, Rooms::at)),
    }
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
pub fn serve(rooms: Rooms) -> Result<()> {
    let mut guest = Guest::new(rooms);
    mcp::serve(
        &mut guest,
        BufReader::new(io::stdin().lock()),
        io::stdout().lock(),
    )
}

fn open(rooms: &Rooms, name: &str, topic: String, members: &[String], rounds: u32) -> Result<()> {
    let members = match members.is_empty() {
        true => usual_members(),
        false => members.iter().map(|m| member(m)).collect::<Result<_>>()?,
    };
    let setup = Setup {
        topic,
        members,
        rounds,
    };
    let room = rooms.open_new(name, setup)?;
    let names: Vec<String> = room
        .setup
        .members
        .iter()
        .map(|m| format!("{} ({})", m.name, m.agent.agent().command()))
        .collect();
    println!(
        "Opened {name} with {}, {rounds} rounds at most.\nStart its agents here: envai room start {name}",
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

fn show(room: &Room, follow: bool) -> Result<()> {
    let mut shown = Shown::default();
    loop {
        let over = shown.more(room)?;
        if over || !follow {
            return Ok(());
        }
        thread::sleep(LOOK_EVERY);
    }
}

/// What of a room the terminal has been shown.
#[derive(Default)]
pub struct Shown {
    seen: u64,
    status: String,
    topic: bool,
}

impl Shown {
    /// Prints what is new and where the room stands when that changed. True
    /// once the room is closed and summed up: there will be nothing more.
    pub fn more(&mut self, room: &Room) -> Result<bool> {
        if !self.topic {
            println!(
                "Room {}: {}\n",
                room.name,
                printable_text(&room.setup.topic)
            );
            self.topic = true;
        }
        let entries = room.entries()?;
        let new: Vec<Entry> = entries
            .iter()
            .filter(|e| e.id > self.seen)
            .cloned()
            .collect();
        if let Some(last) = new.last() {
            self.seen = last.id;
            println!("{}\n", printable_text(&view::entries(&room.setup, &new)));
        }
        let now = state(&room.setup, &entries);
        let status = view::status(&room.setup, &now);
        if status != self.status {
            println!("— {status}");
            self.status = status;
        }
        Ok(matches!(
            now,
            State::Closed {
                summary_due: false,
                ..
            }
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
