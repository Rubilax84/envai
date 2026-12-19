use super::*;

mod commands;
mod defaults;
mod discussion;
mod forms;
mod headers;
mod idempotent;
mod key_value;
mod line;
mod linear;
mod next_line;
mod readable;

const TAIL: &str = "0123456789abcdef";

fn masked_alone(token: &str) {
    assert_eq!(
        mask(&format!("key {token} end")),
        "key [masked] end",
        "{token}"
    );
}

#[test]
fn masks_every_known_prefix_and_leaves_short_tokens() {
    for prefix in [
        "sk-ant-",
        "sk-",
        "ghp_",
        "gho_",
        "ghu_",
        "ghs_",
        "ghr_",
        "github_pat_",
        "glpat-",
        "xoxb-",
        "xoxp-",
        "AIza",
    ] {
        masked_alone(&format!("{prefix}{TAIL}"));
    }
    assert_eq!(mask(concat!("AKIA", "IOSFODNN7EXAMPLE")), "[masked]");
    assert_eq!(mask("AKIAlowercase12345678"), "AKIAlowercase12345678");
    assert_eq!(mask("sk-x"), "sk-x");
    assert_eq!(mask("sk-123456789012345"), "sk-123456789012345");
    assert_eq!(mask("task-0123456789abcdef"), "task-0123456789abcdef");
}

#[test]
fn masks_stripe_slack_and_temporary_aws_keys() {
    for prefix in ["sk_live_", "sk_test_", "rk_live_", "rk_test_", "xoxa-"] {
        masked_alone(&format!("{prefix}{TAIL}"));
    }
    assert_eq!(
        mask(concat!("id ASIA", "IOSFODNN7EXAMPLE.")),
        "id [masked]."
    );
}

#[test]
fn masks_hugging_face_and_npm_tokens_but_not_identifiers_they_start() {
    masked_alone(concat!("hf_", "AbCdEfGh0123456789IjKlMnOpQr"));
    masked_alone(concat!("hf_", "AbCdEfGhIjKlMnOpQrStUvWxYzAbCdEfGh"));
    masked_alone(concat!("npm_", "AbCdEfGh0123456789IjKlMnOpQrSt"));
    for plain in [
        "hf_hub_download_function_name",
        "npm_config_cache_directory",
        concat!("hf_", "AbCdEfGhIjKlMnOpQrStUv"),
        concat!("hf_", "abcdefghijklmnopqrstuvwxyzabcdefgh"),
        concat!("npm_", "AbCdEf0123456789Gh_suffix"),
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn masks_the_tokens_of_more_providers_and_leaves_their_prefix_alone() {
    masked_alone(concat!("dckr_pat_", "MGui6fzb0IdiawkFawDwHEcdokl"));
    let hex64 = "0123456789abcdef".repeat(4);
    for token in [
        format!("dckr_pat_{TAIL}xyzw"),
        format!("dckr_oat_{TAIL}xyzw"),
        format!("glsa_{TAIL}{TAIL}_0123abcd"),
        format!("glc_{TAIL}{TAIL}"),
        format!("glcbt-{TAIL}xyzw"),
        format!("glft-{TAIL}xyzw"),
        format!("glagent-{TAIL}xyzw"),
        format!("sntrys_{TAIL}{TAIL}{TAIL}"),
        format!("sntryu_{hex64}"),
        format!("PMAK-{TAIL}{TAIL}-{TAIL}{TAIL}"),
        format!("rubygems_{TAIL}{TAIL}{TAIL}"),
        format!("pscale_tkn_{TAIL}{TAIL}"),
        format!("pscale_pw_{TAIL}{TAIL}"),
        format!("doo_v1_{hex64}"),
        format!("dor_v1_{hex64}"),
        format!("shppa_{TAIL}{TAIL}"),
        concat!("NRAK-", "0123456789ABCDEFGHIJKLMNOPQ").to_owned(),
        format!("phx_{TAIL}{TAIL}abcdefgh"),
        format!("pplx-{TAIL}{TAIL}abcdefgh"),
        format!("nvapi-{TAIL}{TAIL}-abcdefgh"),
        format!("tvly-dev-{TAIL}abcd"),
        format!("sbp_{TAIL}{TAIL}01234567"),
        format!("sb_secret_{TAIL}abcdefgh"),
    ] {
        masked_alone(&token);
    }
    for plain in [
        "dckr_pat_short",
        "glc_",
        "sbp_config_value",
        "NRAK-lowercase-words",
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn a_character_that_shows_nothing_hides_no_token() {
    assert_eq!(
        mask("key sk_live_\u{200B}0123456789abcdef end"),
        "key [masked] end"
    );
    assert_eq!(mask("pass\u{2060}word: hunter2pony"), "password: [masked]");
    assert_eq!(mask("plain\u{FEFF} text"), "plain text");
}

#[test]
fn masks_jwts_whole_and_leaves_text_that_only_starts_like_one() {
    let jwt = concat!(
        "eyJ",
        "hbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U"
    );
    assert_eq!(mask(&format!("token {jwt} sent")), "token [masked]");
    let inside_a_run = format!("x-{jwt}");
    assert_eq!(mask(&inside_a_run), "[masked]", "not a JWT, but random");
    assert_eq!(mask("eyJ.eyJ.x"), "eyJ.eyJ.x");
}

#[test]
fn masks_bearer_tokens_in_any_case_only_when_long_enough() {
    assert_eq!(
        mask(concat!(
            "Authorization: Bearer eyJ",
            "hbGciOiJIUzI1NiJ9.abc"
        )),
        "Authorization: Bearer [masked]"
    );
    assert_eq!(
        mask("authorization: bearer 0123456789abcdef"),
        "authorization: bearer [masked]"
    );
    assert_eq!(
        mask("AUTHORIZATION: BEARER 0123456789abcdef"),
        "AUTHORIZATION: BEARER [masked]"
    );
    assert_eq!(
        mask(r#"{"auth": "Bearer 0123456789abcdef"}"#),
        r#"{"auth": "Bearer [masked]"}"#
    );
    assert_eq!(mask("Bearer short"), "Bearer [masked]", "a secret's name");
}

#[test]
fn masks_pem_private_key_blocks_and_leaves_public_certs() {
    let pem = "before\n-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAK\n-----END RSA PRIVATE KEY-----\nafter";
    assert_eq!(mask(pem), "before\n[masked]\nafter");
    let truncated = "-----BEGIN PRIVATE KEY-----\nMIIEowIBAAK";
    assert_eq!(mask(truncated), "[masked]");
    let cert = "-----BEGIN CERTIFICATE-----\nABC\n-----END CERTIFICATE-----";
    assert_eq!(mask(cert), cert);
}

#[test]
fn masks_the_password_of_a_url_and_keeps_the_rest() {
    assert_eq!(
        mask("postgres://app:hunter2@db.local:5432/app"),
        "postgres://app:[masked]@db.local:5432/app"
    );
    assert_eq!(mask("redis://:pw@cache"), "redis://:[masked]@cache");
    assert_eq!(mask("https://u:p@ss@host/x"), "https://u:[masked]@host/x");
    for plain in [
        "https://example.com:8080/path?a=b@c",
        "ssh://git@example.com/repo",
        "mailto:me@example.com",
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn masks_the_password_of_user_password_at_host_without_a_scheme() {
    for (line, shown) in [
        (
            "log in as bob:hunter2pony@host now",
            "log in as bob:[masked]@host now",
        ),
        ("bob:hunter$two@10.0.0.5", "bob:[masked]@10.0.0.5"),
        ("(root:Pa55@db)", "(root:[masked]@db)"),
        ("a.b:x9@h", "a.b:[masked]@h"),
        ("password:hunter2@pony rest", "password:[masked]"),
    ] {
        assert_eq!(mask(line), shown, "{line}");
        assert_eq!(mask(shown), shown, "masking twice: {line}");
    }
    let long = format!("bob:{}1@host", "a".repeat(64));
    for plain in [
        "mailto:me@example.com",
        "email:bob@example.com",
        "to:first.last@example.org",
        "bob:correcthorse@host",
        "bob:hunter2@",
        "bob:hunter2@-x",
        "bob:hunter2 @host",
        "bob:@host",
        ":hunter2@host",
        "bob hunter2@host",
        "x-bob:12@host",
        "bob:$PASS1@host",
        "bob:[masked]@host",
        "bob:a1:b@host",
        "_bob:hunter2@host",
        long.as_str(),
    ] {
        assert_eq!(mask(plain), plain, "{plain}");
    }
}
