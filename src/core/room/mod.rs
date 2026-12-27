//! A room where agents discuss one topic in turns, each through the same MCP
//! server, until they agree or the rounds run out. envai keeps the room and
//! starts the agents; the agents only ever talk to the room.

pub mod chain;
pub mod entry;
pub mod floor;
mod gist;
pub mod guest;
pub mod guests;
mod left;
pub mod list;
pub mod mcp;
pub mod quote;
pub mod reach;
pub mod recent;
pub mod review;
pub mod spent;
pub mod store;
pub mod tail;
pub mod turns;
pub mod view;
