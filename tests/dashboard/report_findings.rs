//! How the doctor's findings stand on the screen.

use envai::core::doctor::{Finding, Verdict};
use envai::ui::report::findings;

fn plain(text: &str) -> String {
    let mut kept = String::new();
    let mut parts = text.split('\u{1b}');
    kept.push_str(parts.next().unwrap_or_default());
    for part in parts {
        kept.push_str(part.split_once('m').map_or("", |(_, rest)| rest));
    }
    kept
}

#[test]
fn what_says_more_than_a_line_stands_apart() {
    let told = |title, detail| Finding::new(Verdict::Good, title, detail);
    let all = [
        told("a", "1"),
        told("b", "2"),
        told("c", "3\n4"),
        told("d", "5\n6"),
        told("e", "7"),
        told("f", "8"),
    ];
    assert_eq!(
        plain(&findings(&all)),
        "✓ a\n  1\n✓ b\n  2\n\n✓ c\n  3\n  4\n\n✓ d\n  5\n  6\n\n✓ e\n  7\n✓ f\n  8"
    );
    assert_eq!(plain(&findings(&all[2..3])), "✓ c\n  3\n  4");
    assert_eq!(findings(&[]), "");
}
