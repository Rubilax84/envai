use envai::core::named::{Named, parse as any_parse, show};
use envai::core::sites::checked;

fn parse(raw: &str) -> anyhow::Result<Named> {
    any_parse(raw, checked)
}

#[test]
fn sites_are_named_or_all_or_none() {
    for (raw, shown) in [
        ("any", "any"),
        ("", "any"),
        (" any ", "any"),
        ("none", "none"),
        ("github.com", "github.com"),
        ("b.org, GitHub.com,b.org", "b.org,github.com"),
        (
            "*.npmjs.org,localhost,1.1.1.1",
            "*.npmjs.org,1.1.1.1,localhost",
        ),
    ] {
        let sites = parse(raw).unwrap();
        assert_eq!(show(&sites), shown, "{raw}");
        assert_eq!(parse(&show(&sites)).unwrap(), sites);
    }
    assert!(parse("any").unwrap().is_none());
    assert_eq!(parse("none").unwrap(), Some(Vec::new()));
}

/// Claude would read some of these as more than was meant, or as nothing.
#[test]
fn what_is_not_a_site_is_refused() {
    for raw in [
        "*",
        "*.com",
        "*.",
        "a.*.com",
        "**.a.com",
        "https://github.com",
        "github.com/x",
        "github.com:443",
        "a b.com",
        ".com",
        "a..com",
        "github.com.",
        "a.com,none",
        "a.com,*",
        ",",
        "a.com,",
        "github",
        "*.localhost",
        "a.com,any",
    ] {
        assert!(parse(raw).is_err(), "{raw}");
    }
}
