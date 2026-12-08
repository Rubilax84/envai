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
        mask("Authorization? ya29.a0AfH6SMBx3kq_example-Token9"),
        "Authorization? [masked]"
    );
    assert_eq!(mask("ya29.short"), "ya29.short");
}

#[test]
fn masks_the_lines_of_a_yaml_block_scalar_under_a_secrets_name() {
    for (yaml, shown) in [
        (
            "db:\n  password: |\n    line one\n    line two\nnext: x",
            "db:\n  password: |\n    [masked]\n    [masked]\nnext: x",
        ),
        (
            "private_key: >-\n  abc\n\n  def\nuser: x",
            "private_key: >-\n  [masked]\n\n  [masked]\nuser: x",
        ),
        ("token: |\r\n  abc\r\n", "token: |\r\n  [masked]\r\n"),
    ] {
        assert_eq!(mask(yaml), shown, "{yaml:?}");
    }
}

#[test]
fn leaves_a_block_scalar_with_nothing_under_it_or_not_a_secrets() {
    for plain in [
        "password: |\nnext: x",
        "  password: |\n  sibling: x",
        "password: |",
        "password: | x\n  y",
        "notes: |\n  password is here",
        "password: |+++\n  abc",
    ] {
        assert_eq!(mask(plain), plain, "{plain:?}");
    }
}
