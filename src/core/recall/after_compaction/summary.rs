//! What the first prompt after a compaction is also searched by: the work
//! that was in flight, the compaction summary's last sections. Each
//! section's best few pool entries are put back with the prompt's own; the
//! summary itself is already in the agent's context.

use crate::core::recall::bm25::{self, Bag};

const QUERY_SECTIONS: usize = 2;
const QUERY_CHARS: usize = 1500;
/// Entries a section brings, before the byte cap.
const HITS_PER_QUERY: usize = 3;

/// The indices in `bags` of the entries closest to the summary's last
/// sections that may be put back (`eligible`), best first per section, no
/// repeats.
pub(super) fn closest(summary: &str, bags: &[&Bag], eligible: &[bool]) -> Vec<usize> {
    let mut found: Vec<usize> = Vec::new();
    for query in queries(summary) {
        let best = bm25::top_k(&bm25::query_terms(&query), bags, bags.len());
        let may = best.into_iter().filter(|&index| eligible[index]);
        for index in may.take(HITS_PER_QUERY) {
            if !found.contains(&index) {
                found.push(index);
            }
        }
    }
    found
}

/// The last sections of the summary, each cut short; without headings, its end.
/// A heading starts with `#` or `N. ` unindented: an indented `3.` is an item.
fn queries(summary: &str) -> Vec<String> {
    let mut sections: Vec<String> = vec![String::new()];
    for line in summary.lines() {
        if is_heading(line) {
            sections.push(String::new());
        }
        let section = sections.last_mut().expect("never empty");
        section.push_str(line);
        section.push('\n');
    }
    sections.retain(|section| !section.trim().is_empty());
    let last = sections.len().saturating_sub(QUERY_SECTIONS);
    sections[last..]
        .iter()
        .map(|section| section.chars().take(QUERY_CHARS).collect())
        .collect()
}

fn is_heading(line: &str) -> bool {
    let digits = line.chars().take_while(char::is_ascii_digit).count();
    line.starts_with('#') || (digits > 0 && line[digits..].starts_with(". "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::recall::bm25::WEIGHT_USER;

    #[test]
    fn heading_and_queries_take_last_two_sections() {
        for h in ["# Work", "## Next", "8. Current Work:", "12. Next step"] {
            assert!(is_heading(h), "{h}");
        }
        for not_h in [
            "  12. Next",
            " # indented",
            "8.5 percent",
            "1.",
            "- 1. item",
            "",
        ] {
            assert!(!is_heading(not_h), "{not_h}");
        }
        let summary = "intro\n1. Request:\n ask\n2. Work:\n doing\n3. Next:\n then";
        assert_eq!(
            queries(summary),
            ["2. Work:\n doing\n", "3. Next:\n then\n"]
        );
        assert_eq!(queries("no headings at all"), ["no headings at all\n"]);
        let long = "a".repeat(QUERY_CHARS + 50);
        assert_eq!(queries(&long)[0].chars().count(), QUERY_CHARS);
    }

    #[test]
    fn closest_takes_each_section_s_best_without_repeats() {
        let texts = [
            "port_7419 deploy",
            "verify the port_7419",
            "unrelated",
            "port_7419 verify port_7419 from a tool",
        ];
        let bags: Vec<Bag> = texts
            .iter()
            .map(|t| Bag::from_weighted(&[(t, WEIGHT_USER)]))
            .collect();
        let refs: Vec<&Bag> = bags.iter().collect();
        let eligible = [true, true, true, false];
        let found = closest(
            "1. Work:\n port_7419\n2. Next:\n verify port_7419",
            &refs,
            &eligible,
        );
        assert_eq!(found.len(), 2, "{found:?}");
        assert!(!found.contains(&2) && !found.contains(&3), "{found:?}");
    }
}
