use super::*;

mod commands;
mod connection;
mod forms;
mod headers;
mod idempotent;
mod key_value;
mod linear;
mod readable;
mod switches;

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
    assert_eq!(mask("AKIAIOSFODNN7EXAMPLE"), "[masked]");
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
    assert_eq!(mask("id ASIAIOSFODNN7EXAMPLE."), "id [masked].");
}

#[test]
fn masks_hugging_face_and_npm_tokens_but_not_identifiers_they_start() {
    masked_alone("hf_AbCdEfGh0123456789IjKlMnOpQr");
    masked_alone("npm_AbCdEfGh0123456789IjKlMnOpQrSt");
    for plain in [
        "hf_hub_download_function_name",
        "npm_config_cache_directory",
        "hf_AbCdEfGhIjKlMnOpQrStUv",
        "npm_AbCdEf0123456789Gh_suffix",
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn masks_jwts_whole_and_leaves_text_that_only_starts_like_one() {
    let jwt = "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U";
    assert_eq!(mask(&format!("token {jwt} sent")), "token [masked] sent");
    let inside_a_run = format!("x-{jwt}");
    assert_eq!(mask(&inside_a_run), inside_a_run, "not a run of its own");
    for plain in [
        "eyJhbGciOiJIUzI1NiJ9.",
        "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIx.",
        "eyJ.eyJ.x",
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn masks_bearer_tokens_in_any_case_only_when_long_enough() {
    assert_eq!(
        mask("Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.abc"),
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
    assert_eq!(mask("Bearer short"), "Bearer short");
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
