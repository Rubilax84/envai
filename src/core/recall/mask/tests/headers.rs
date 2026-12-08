use crate::core::recall::mask::mask;

const BASIC: &str = "dXNlcjpwYXNzd29yZA==";
const HEX: &str = "0123456789abcdef0123456789abcdef01234567";

#[test]
fn masks_the_credentials_after_an_authorization_scheme() {
    assert_eq!(
        mask(&format!("Authorization: Basic {BASIC}")),
        "Authorization: Basic [masked]"
    );
    assert_eq!(
        mask(&format!(r#"{{"Authorization": "Basic {BASIC}"}}"#)),
        r#"{"Authorization": "Basic [masked]"}"#
    );
    assert_eq!(
        mask(&format!(r#""Authorization": "token {HEX}""#)),
        r#""Authorization": "token [masked]""#
    );
    assert_eq!(
        mask(r#"{\"authorization\":\"Bearer abc\"}"#),
        r#"{\"authorization\":\"Bearer [masked]\"}"#
    );
    assert_eq!(
        mask(&format!("Proxy-Authorization: basic {BASIC}")),
        "Proxy-Authorization: basic [masked]"
    );
}

#[test]
fn leaves_an_authorization_without_a_known_scheme_and_credentials() {
    for plain in [
        "Authorization: see the docs",
        "Authorization: Basic",
        "Authorization: Basic ",
        "Authorization:Basicabc",
        "Authorization: Basic:abc",
        "Authorization: Basic [masked]",
        "authorization_url: https://example.com",
        "Authorization::new(x)",
        "Authorizations: Basic abc",
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn masks_every_cookie_and_the_first_set_cookie_pair() {
    assert_eq!(
        mask("Cookie: session=0123456789abcdef"),
        "Cookie: session=[masked]"
    );
    assert_eq!(
        mask("cookie: a=1; b=2;c=3 rest"),
        "cookie: a=[masked]; b=[masked];c=[masked] rest"
    );
    assert_eq!(
        mask("Set-Cookie: session=0123456789abcdef; Path=/; HttpOnly"),
        "Set-Cookie: session=[masked]; Path=/; HttpOnly"
    );
    assert_eq!(
        mask(r#""Cookie": "sid=abc""#),
        r#""Cookie": "sid=[masked]""#
    );
    assert_eq!(mask("Cookie: a=; b=2"), "Cookie: a=; b=[masked]");
}

#[test]
fn leaves_cookie_text_with_no_pair_to_mask() {
    for plain in [
        "Cookie: none here",
        "Cookie: =abc",
        "Cookie: a=",
        "Cookie: a=[masked]",
        "cookie_jar: a=1",
        "Cookie::from(a=b)",
        "a cookie: tasty",
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn masks_the_path_of_a_slack_webhook() {
    assert_eq!(
        mask("curl https://hooks.slack.com/services/T0000000/B0000000/XXXXXXXXXXXXXXXX -d x"),
        "curl https://hooks.slack.com/services/[masked] -d x"
    );
    for plain in [
        "https://hooks.slack.com/services/",
        "https://hooks.slack.com/services/?x",
        "xhooks.slack.com/services/T0/B0/X",
    ] {
        assert_eq!(mask(plain), plain);
    }
}
