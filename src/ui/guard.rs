//! What `envai guard` and `envai review` print.

use std::fmt::Write as _;

use crate::core::guard::Weight;
use crate::core::guard::journal::{DAYS_KEPT, Record};
use crate::core::guard::review::{Flagged, Review};
use crate::core::guard::summary::Summary;
use crate::core::guard::tally::Tally;
use crate::core::text::printable_text;

use super::theme::{accent, bad, dim, good};

/// How many of those who get the most are shown.
const RECIPIENTS: usize = 8;

/// Whether the guard keeps a journal for a profile.
pub fn state(profile: &str, agent: &str, is_on: bool) -> String {
    let state = match is_on {
        true => good("on"),
        false => dim("off"),
    };
    format!("  {:<24} {:<12} {state}", printable_text(profile), agent)
}

/// Said under a profile whose hook an older envai put there.
pub fn older(profile: &str) -> String {
    let command = accent(format!("envai guard on {}", printable_text(profile)));
    format!("    this hook is older and sees no calls of MCP tools; {command} renews it")
}

/// The journal's own page.
pub fn journal(summary: &Summary) -> String {
    let (Some(first), Some(last)) = (summary.days.keys().next(), summary.days.keys().last()) else {
        return "The journal is empty: nothing was noticed yet.".to_owned();
    };
    let asked = summary.asked();
    let mut page = format!(
        "Journal of {first} to {last} (each day is kept for {DAYS_KEPT} days)\n  {} worth a question",
        accent(calls(asked)),
    );
    if let Some((day, count)) = summary.worst() {
        let _ = write!(page, ", at most {count} in a day ({day})");
    }
    for (rule, count) in &summary.rules {
        let _ = write!(page, "\n    {:<22} {count}", printable_text(rule));
    }
    let _ = write!(page, "\n  {} only noted", calls(summary.noted));
    if summary.unread > 0 {
        let _ = write!(page, "\n  {} not read whole", calls(summary.unread));
    }
    page.push_str(&outward(&summary.outward));
    if !summary.cut.is_empty() {
        let days = printable_text(&summary.cut.join(", "));
        let _ = write!(
            page,
            "\n  not all of it is known of {days}: too much for one day"
        );
    }
    if !summary.latest.is_empty() {
        page.push_str("\n\nThe latest worth a question:");
    }
    for record in &summary.latest {
        page.push_str(&recorded(record));
    }
    page
}

fn recorded(record: &Record) -> String {
    let time = printable_text(&record.time.replacen('T', " ", 1));
    let agent = record.agent.agent().title();
    let folder = record
        .folder
        .as_ref()
        .map(|folder| folder.to_string_lossy());
    let folder = printable_text(&folder.unwrap_or_default());
    let mut text = format!("\n  {time}  {agent}  {}", dim(folder));
    for found in record.found.iter().filter(|found| found.asks) {
        text.push_str(&part(&found.rule, &found.part));
    }
    text
}

/// What a review found: all of it, or only what is worth a question.
pub fn review(review: &Review, sessions: usize, all: bool) -> String {
    let least = if all { Weight::Note } else { Weight::Ask };
    let worth = review.worth(least);
    let mut page = String::new();
    for each in &worth {
        page.push_str(&flagged(each));
        page.push('\n');
    }
    let noted = review.worth(Weight::Note).len() - review.worth(Weight::Ask).len();
    let _ = write!(
        page,
        "{} of {}: {} worth a question, {noted} only noted",
        calls(review.calls),
        counted(sessions, "transcript"),
        accent(review.worth(Weight::Ask).len()),
    );
    if !all && noted > 0 {
        page.push_str(" (--all shows them)");
    }
    if review.untold > 0 {
        let _ = write!(
            page,
            "\n{} of Codex ran programs whose commands its transcript does not tell",
            calls(review.untold),
        );
    }
    if review.unread > 0 {
        let _ = write!(page, "\n{} not read whole", calls(review.unread));
    }
    page.push_str(&outward(&review.outward));
    if review.unknown > 0 {
        let _ = write!(
            page,
            "\n\n{} of MCP tools whose names do not say whether they change anything",
            calls(review.unknown),
        );
    }
    page
}

/// What went outside this computer, a part of its own; empty where nothing
/// did.
fn outward(tally: &Tally) -> String {
    let Some((day, most)) = tally.worst() else {
        return String::new();
    };
    let mut text = format!(
        "\n\nGoing outside this computer: {}, at most {most} in a day ({day})",
        accent(calls(tally.calls)),
    );
    let _ = write!(
        text,
        "\n  in {}, {} of the calls also worth a question",
        counted(tally.sessions(), "session"),
        tally.asked,
    );
    for often in tally.kinds() {
        let (name, (day, most)) = (often.kind.name(), often.worst);
        let _ = write!(text, "\n    {name:<18} {:>5}", often.calls);
        text.push_str(&dim(format!("  at most {most} in a day ({day})")));
    }
    let often = tally.recipients(RECIPIENTS);
    if !often.is_empty() {
        text.push_str("\n  most often to");
    }
    for (kind, to, count) in often {
        let _ = write!(
            text,
            "\n    {:<18} {count:>5}  {}",
            kind.name(),
            printable_text(to)
        );
    }
    if tally.unnamed > 0 {
        let _ = write!(text, "\n  {} not saying to whom", calls(tally.unnamed));
    }
    text
}

fn flagged(each: &Flagged) -> String {
    let times = match each.times {
        1 => String::new(),
        times => format!(" ×{times}"),
    };
    let rule = match each.weight {
        Weight::Ask => bad(each.rule),
        Weight::Note => dim(each.rule),
    };
    format!(
        "{}  {}  {rule}{times}  {}\n    {}\n",
        each.time,
        each.session,
        dim(each.why),
        printable_text(&each.part),
    )
}

fn part(rule: &str, part: &str) -> String {
    format!(
        "\n    {}  {}",
        bad(printable_text(rule)),
        printable_text(part)
    )
}

fn calls(count: usize) -> String {
    counted(count, "call")
}

fn counted(count: usize, thing: &str) -> String {
    match count {
        1 => format!("1 {thing}"),
        count => format!("{count} {thing}s"),
    }
}
