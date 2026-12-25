use super::*;

fn outward(each: &[(Kind, Option<&str>)]) -> Vec<Outward> {
    let each = each.iter().map(|(kind, to)| Outward {
        kind: *kind,
        to: to.map(str::to_owned),
    });
    each.collect()
}

#[test]
fn calls_are_counted_by_kind_day_and_recipient() {
    let mut tally = Tally::default();
    let push = outward(&[(Kind::Push, Some("origin main"))]);
    // Two branches and a letter in one call.
    let many = outward(&[
        (Kind::Push, Some("origin main")),
        (Kind::Push, Some("origin dev")),
        (Kind::Push, Some("origin dev")),
        (Kind::Send, None),
    ]);
    tally.add("1", "a", &push, false);
    tally.add("2", "a", &many, true);
    tally.add("2", "b", &push, false);
    tally.add(
        "3",
        "",
        &outward(&[(Kind::Send, None), (Kind::Send, None)]),
        false,
    );
    tally.add("3", "c", &[], true);
    assert_eq!((tally.calls, tally.asked, tally.unnamed), (4, 1, 2));
    // One without a session's id is not taken for a session.
    assert_eq!(tally.sessions(), 2);
    assert_eq!(tally.worst(), Some(("2", 2)));
    let often = |kind, calls, worst| Often { kind, calls, worst };
    assert_eq!(
        tally.kinds().collect::<Vec<_>>(),
        [
            often(Kind::Push, 3, ("2", 2)),
            often(Kind::Send, 2, ("2", 1))
        ]
    );
    let main = (Kind::Push, "origin main", 3);
    assert_eq!(tally.recipients(8), [main, (Kind::Push, "origin dev", 1)]);
    assert_eq!(tally.recipients(1), [main]);
}

#[test]
fn nothing_outside_has_no_worst_day() {
    let tally = Tally::default();
    assert_eq!((tally.worst(), tally.kinds().count()), (None, 0));
}
