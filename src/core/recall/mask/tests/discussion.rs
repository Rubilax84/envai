use super::*;

#[test]
fn words_about_secrets_are_kept_whole() {
    for said in [
        "mask secrets in what is posted, as a second net",
        "bind a launch token to the member, then start it",
        "a logged-in browser has cookies and `gh` has a token, so ask first",
        "the password is never shown to the model",
    ] {
        assert_eq!(mask_discussion(said), said);
    }
}

#[test]
fn a_label_a_known_shape_and_a_random_piece_are_masked() {
    let random = "q7Zp2LxV9mKc4RtB8nWd3YhS";
    for (said, kept) in [
        ("DB_PASSWORD=winter2024 is set", "DB_PASSWORD=[masked]"),
        ("password: winter2024", "password: [masked]"),
        (&format!("found ghp_{TAIL} there"), "found [masked] there"),
        (
            &format!("it holds {random} there"),
            "it holds [masked] there",
        ),
        (
            "see https://me:winter@example.com/x",
            "see https://me:[masked]@example.com/x",
        ),
    ] {
        assert_eq!(mask_discussion(said), kept);
    }
}

#[test]
fn masking_a_discussion_twice_changes_nothing() {
    let said = format!("token: abcdef123\nthe token ghp_{TAIL} and a secret plan");
    let once = mask_discussion(&said);
    assert_eq!(mask_discussion(&once), once);
    assert!(once.ends_with("[masked] and a secret plan"), "{once}");
}
