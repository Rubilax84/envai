//! Run with rustc so the benchmark uses the production code without linking
//! the UI or requiring a public API for internal ranking functions.
#[path = "../src/core/recall/per_session.rs"]
mod per_session;

use std::cell::Cell;
use std::hash::{Hash, Hasher};
use std::hint::black_box;
use std::time::Instant;

struct Session<'a>(usize, &'a Cell<usize>);

impl Hash for Session<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

impl PartialEq for Session<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.1.set(self.1.get() + 1);
        self.0 == other.0
    }
}

impl Eq for Session<'_> {}

fn main() {
    // Each session matches twice. Keep one hit and count the hidden match.
    for (sessions, limit) in [(10_000, 10), (10_000, 10_000), (50_000, 50_000)] {
        let all: Vec<usize> = (0..sessions).chain(0..sessions).collect();
        let picks = per_session::cap(&all, |id| *id, 1, limit);
        let comparisons = Cell::new(0);
        let grouped = per_session::grouped(&picks, &all, |id| Session(*id, &comparisons));
        assert!(grouped.into_iter().eq((0..limit).map(|id| (id, 1))));
        // Allow for hash collisions. A linear scan of every previous group
        // would make about 50 million comparisons at 10,000 displayed hits.
        assert!(
            comparisons.get() <= 20 * (all.len() + picks.len()),
            "{} key comparisons for {limit} picks in {sessions} sessions",
            comparisons.get()
        );

        let mut times = [std::time::Duration::ZERO; 9];
        for time in &mut times {
            let start = Instant::now();
            black_box(per_session::grouped(&picks, &all, |id| *id));
            *time = start.elapsed();
        }
        times.sort_unstable();
        println!("{sessions} sessions, {limit} picks, median {:?}", times[4]);
    }
}
