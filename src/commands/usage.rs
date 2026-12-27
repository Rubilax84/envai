use super::app::App;
use super::limits::subject;
use crate::core::{agent::AgentKind, text::printable};
use crate::ui::limits;
use anyhow::Result;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

pub fn run(app: &App, agent: Option<AgentKind>, json: bool) -> Result<()> {
    let now = SystemTime::now();
    let profiles: Vec<_> = app
        .profiles()?
        .list
        .into_iter()
        .filter(|p| agent.is_none_or(|a| a == p.agent))
        .collect();
    // Each profile may wait on its agent's own command: read side by side.
    let rows = side_by_side(&profiles, |p| {
        let adapter = p.agent.adapter();
        let usage = (adapter.usage)(&subject(app, p), now);
        (adapter.agent.title(), printable(&p.name), usage)
    });
    if json {
        let data: Vec<_> = rows
            .iter()
            .map(|(agent, profile, usage)| {
                json!({
                    "agent": agent, "profile": profile, "usage": usage
                })
            })
            .collect();
        println!("{}", serde_json::to_string_pretty(&data)?);
    } else if rows.is_empty() {
        println!("No matching profiles. Run envai init to set up this folder.");
    } else {
        let width = rows
            .iter()
            .map(|r| r.1.chars().count())
            .max()
            .unwrap_or(0)
            .max(7);
        println!(
            "{:14} {:width$}  Usage and resets (UTC)",
            "Agent", "Profile"
        );
        for (agent, profile, usage) in rows {
            println!(
                "{agent:14} {profile:width$}  {}",
                limits::describe(&usage, now)
            );
        }
    }
    Ok(())
}

/// How many are read at once: each may start its agent's own command, which
/// takes a processor and a quarter of a GB while it runs.
const AT_ONCE: usize = 3;

/// `read` of each of `items`, a few at a time, in their order.
pub fn side_by_side<T: Sync, R: Send>(items: &[T], read: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let take = || {
        let at = next.fetch_add(1, Ordering::Relaxed);
        items.get(at).map(|item| (at, read(item)))
    };
    let mut done: Vec<_> = std::thread::scope(|scope| {
        let readers: Vec<_> = (0..items.len().min(AT_ONCE))
            .map(|_| scope.spawn(|| std::iter::from_fn(take).collect::<Vec<_>>()))
            .collect();
        readers
            .into_iter()
            .flat_map(|reader| {
                reader
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    done.sort_by_key(|(at, _)| *at);
    done.into_iter().map(|(_, read)| read).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{Duration, Instant};

    #[test]
    fn profiles_are_read_side_by_side_and_kept_in_order() {
        let items = [3, 1, 2];
        let running = AtomicUsize::new(0);
        let read = |item: &i32| {
            running.fetch_add(1, Ordering::SeqCst);
            // Read one after another, the first would wait out the deadline
            // alone.
            let deadline = Instant::now() + Duration::from_secs(5);
            while running.load(Ordering::SeqCst) < items.len() && Instant::now() < deadline {
                std::thread::sleep(Duration::from_millis(1));
            }
            (*item, running.load(Ordering::SeqCst) == items.len())
        };
        assert_eq!(
            side_by_side(&items, read),
            [(3, true), (1, true), (2, true)]
        );
        assert!(side_by_side(&[] as &[i32], |_| ()).is_empty());
    }

    #[test]
    fn no_more_than_a_few_are_read_at_once_and_none_is_left_out() {
        let items: Vec<_> = (0..12).collect();
        let (running, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let read = side_by_side(&items, |item| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            most.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(5));
            running.fetch_sub(1, Ordering::SeqCst);
            *item
        });
        assert_eq!(read, items);
        assert!(most.load(Ordering::SeqCst) <= AT_ONCE);
    }
}
