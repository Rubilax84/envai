//! What `--compact` saves: the bytes a search prints with it and without,
//! for the same hits of the same synthetic sessions. Bytes, not tokens: what
//! an agent pays also hangs on its tokenizer and on what it opens afterwards.

use std::path::Path;

use crate::codex_rollouts::write_rollout;
use crate::commit_fixture::{run_envai, said, stdout_of, write};
use crate::support::*;

/// Of the bytes of a plain search, the most a compact one may print: a little
/// over what it does, since a line may gain a word and not a second line.
const MOST_PERCENT: usize = 72;

/// Three Claude sessions, one of them in Ukrainian, that each open with a long
/// prompt and speak of the relay in more entries than a search shows of one
/// session, and a Codex one.
fn sessions(world: &World, app: &Path) {
    write_account(world, ".claude", "alice@example.com");
    for n in 0..3 {
        let around = if n % 2 == 0 {
            "the gateway keeps each beacon until the window closes "
        } else {
            "шлюз тримає кожен маяк доки вікно не зачиниться "
        };
        let long = |word: &str| format!("{0}{word} relay {0}", around.repeat(6));
        let mut lines = vec![said("user", 1, &long("asked"))];
        lines.extend((2..7).map(|minute| said("assistant", minute, &long("step"))));
        let id = format!("5ize000{n}-0000-4000-8000-00000000aaaa");
        write(world, ".claude", app, &id, &lines);
    }
    let text = format!("relay {}", "beacon window ".repeat(40));
    write_rollout(world, ".codex", "cafe0001", app, &text);
}

/// What a search printed under the line that says where it looked, whose
/// length hangs on the folder.
fn found(world: &World, app: &Path, args: &[&str]) -> String {
    let out = stdout_of(&run_envai(world, app, args));
    let (searched, hits) = out.split_once('\n').unwrap();
    assert!(searched.starts_with("searched:"), "{out}");
    hits.to_owned()
}

/// `<address>#<n>` of each hit, in the order printed.
fn plain_addresses(hits: &str) -> Vec<String> {
    hits.lines()
        .filter(|line| line.contains("  #"))
        .map(|line| {
            let mut words = line.split_whitespace();
            let address = words.next().unwrap();
            let number = words.find(|word| word.starts_with('#')).unwrap();
            format!("{address}{number}")
        })
        .collect()
}

#[test]
fn a_compact_search_prints_the_same_hits_in_fewer_bytes() {
    let world = World::new();
    let app = world.root();
    sessions(&world, &app);

    let plain = found(&world, &app, &["recall", "relay"]);
    let compact = found(&world, &app, &["recall", "--compact", "relay"]);

    let addresses: Vec<_> = compact
        .lines()
        .map(|line| line.split_whitespace().next().unwrap().to_owned())
        .collect();
    assert_eq!(addresses, plain_addresses(&plain), "{plain}\n\n{compact}");
    assert!(addresses.len() >= 10, "{compact}");
    let (of, is) = (plain.len(), compact.len());
    assert!(
        is * 100 <= of * MOST_PERCENT,
        "{is} bytes of {of}, over {MOST_PERCENT}%:\n{compact}"
    );
}
