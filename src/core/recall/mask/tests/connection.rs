use crate::core::recall::mask::mask;

#[test]
fn masks_pwd_as_a_connection_string_writes_it_anywhere() {
    assert_eq!(
        mask("Server=db;User Id=sa;Pwd=hunter2xyz;"),
        "Server=db;User Id=sa;Pwd=[masked];"
    );
    assert_eq!(mask("\"Pwd=s3cr3t\""), "\"Pwd=[masked]\"");
}

#[test]
fn masks_other_cases_of_pwd_only_after_a_server_in_a_connection_string() {
    for (line, shown) in [
        (
            "Server=db;UID=sa;PWD=hunter2xyz",
            "Server=db;UID=sa;PWD=[masked]",
        ),
        (
            "Data Source=db;pwd=hunter2xyz;",
            "Data Source=db;pwd=[masked];",
        ),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
    let far = format!("Server=db;{}PWD=x", "a".repeat(200));
    for plain in [
        "PWD=/Users/someone/work",
        "export PWD=/tmp; ls",
        "Server=db PWD=/tmp",
        "UID=sa;PWD=x",
        "PWD=x;Server=db",
        "Server=db;\nPWD=x;",
        "Server=db;PWD=",
        far.as_str(),
    ] {
        assert_eq!(mask(plain), plain);
    }
}
