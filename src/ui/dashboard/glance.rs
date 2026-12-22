//! What the details say of codeglance for a profile: whether its agent has
//! it, whether Codex still waits for the person's OK, and what that agent
//! looked up through it this week.

use ratatui::style::Stylize;
use ratatui::text::Span;

use super::Seen;
use super::paint::Paint;
use crate::core::codeglance::codex_trust;
use crate::core::codeglance::week::Week;
use crate::core::profile::Profile;

/// The state, then the week where it was counted.
pub(super) fn code_map(seen: &Seen, profile: &Profile, paint: &Paint) -> Vec<Span<'static>> {
    let state = match (
        seen.codeglance.installed,
        seen.codeglance.on.contains(&profile.home),
    ) {
        (false, _) => "not installed".fg(paint.label()),
        (true, true) => "on".fg(paint.moss()),
        (true, false) => Span::raw("off"),
    };
    let waits = seen.codeglance.waiting.contains(&profile.home);
    let asked = waits.then(|| codex_trust::ASK.fg(paint.straw()));
    let week = seen.week(profile).map(|week| said(week).fg(paint.label()));
    std::iter::once(state).chain(asked).chain(week).collect()
}

fn said(week: &Week) -> String {
    format!(
        "This week: {}, {} read whole",
        counted(week.lookups, "lookup"),
        counted(week.whole_file_reads, "file")
    )
}

fn counted(count: u64, thing: &str) -> String {
    match count {
        1 => format!("1 {thing}"),
        count => format!("{count} {thing}s"),
    }
}
