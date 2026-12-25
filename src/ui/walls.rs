//! What a person is told, as Claude starts inside walls, of what they do not
//! hold.

use crate::core::confine::outside::Row;

/// One line, the reasons left to the doctor.
pub fn at_start(rows: &[Row]) -> String {
    let loose = rows.iter().filter(|row| !row.is_held());
    let names: Vec<&str> = loose.map(|row| row.process.name()).collect();
    let names = match names.split_last() {
        None => return "envai: MCP servers and hooks are off, envai's own too".into(),
        Some((last, [])) => (*last).to_owned(),
        Some((last, before)) => format!("{} and {last}", before.join(", ")),
    };
    format!("envai: outside Claude's walls: {names}. More: envai doctor")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::confine::outside::{Process, Status};

    #[test]
    fn a_start_names_what_is_not_held_in_one_line() {
        let row = |process, status| Row {
            process,
            status,
            why: "why".into(),
        };
        let mut rows = vec![
            row(Process::Commands, Status::Walled),
            row(Process::Servers, Status::Off),
        ];
        assert_eq!(
            at_start(&rows),
            "envai: MCP servers and hooks are off, envai's own too"
        );
        rows.push(row(Process::Hooks, Status::Loose));
        assert_eq!(
            at_start(&rows),
            "envai: outside Claude's walls: hooks. More: envai doctor"
        );
        rows.push(row(Process::Helpers, Status::Unknown));
        assert_eq!(
            at_start(&rows),
            "envai: outside Claude's walls: hooks and helper programs. More: envai doctor"
        );
        rows[1].status = Status::Loose;
        assert!(at_start(&rows).contains("MCP servers, hooks and helper programs"));
    }
}
