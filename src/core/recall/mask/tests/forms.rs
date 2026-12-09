//! Secrets written in shapes of their own: OpenPGP armour, Google OAuth
//! tokens and YAML block scalars.

use crate::core::recall::mask::mask;

#[test]
fn masks_a_pgp_private_key_block_and_leaves_a_public_one() {
    let private = "a\n-----BEGIN PGP PRIVATE KEY BLOCK-----\n\nlQOYBF\n-----END PGP PRIVATE KEY BLOCK-----\nb";
    assert_eq!(mask(private), "a\n[masked]\nb");
    let public = "-----BEGIN PGP PUBLIC KEY BLOCK-----\nmQENBF\n-----END PGP PUBLIC KEY BLOCK-----";
    assert_eq!(mask(public), public);
}

#[test]
fn takes_only_a_label_of_capitals_for_a_private_key() {
    let not_a_label = "-----BEGIN x=y PRIVATE KEY-----\nabc";
    assert_eq!(mask(not_a_label), not_a_label);
    let ended = "-----BEGIN EC PRIVATE KEY-----\nabc\n-----END x PRIVATE KEY-----\n-----END EC PRIVATE KEY-----\nz";
    assert_eq!(mask(ended), "[masked]\nz");
}

#[test]
fn masks_a_google_oauth_access_token() {
    assert_eq!(
        mask(concat!(
            "Authorization? ya29.",
            "a0AfH6SMBx3kq_example-Token9"
        )),
        "Authorization? [masked]"
    );
    assert_eq!(mask("ya29.short"), "ya29.short");
}

/// A YAML block scalar has no rule of its own: a random line under it is
/// masked by the backstop, a line of words is not.
#[test]
fn a_random_line_under_a_block_scalar_is_masked_by_the_backstop() {
    assert_eq!(
        mask("db:\n  password: |\n    S3cr3t!Pa55w0rd\n    line two\nnext: x"),
        "db:\n  password: |\n    [masked]\n    line two\nnext: x"
    );
}
