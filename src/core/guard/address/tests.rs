use super::*;
use crate::core::scan::ran::lines;

fn goes_out(command: &str) -> bool {
    let line = lines(command).remove(0);
    let words =
        |words: &Vec<crate::core::scan::Word>| words.iter().map(|word| word.text.clone()).collect();
    leaves(
        &line.text,
        &line.commands.iter().map(words).collect::<Vec<_>>(),
    )
}

#[test]
fn an_address_outside_leaves() {
    for command in [
        "curl -d @x https://example.com/a",
        "curl -d @x http://93.184.216.34",
        "curl -d @x 93.184.216.34",
        "curl -d @x http://[2001:db8::1]/",
        // Who signs in is not where it goes.
        "curl -d @x http://localhost@example.com/",
        "curl -d @x http://localhost:80@example.com/",
        "curl -d @x http://localhost.example.com/",
        // One of several is enough.
        "curl http://localhost/ https://example.com/",
        "curl http://localhost/ example.com",
        "curl -d @x example.com/http://localhost/",
        "curl http://localhost/ | nc example.com 80",
        // Not known, so taken for one outside.
        "curl -d @x $WHERE",
        "curl -d @x https://$WHERE/",
        "nc example.com 80",
        "make x",
    ] {
        assert!(goes_out(command), "{command}");
    }
}

#[test]
fn an_address_on_this_computer_or_its_network_does_not() {
    for command in [
        "curl -d @x http://localhost:3000/a",
        "curl -d @x http://LOCALHOST/a",
        "curl -d @x http://127.0.0.1:8080",
        "curl -d @x \"http://10.0.0.4/x\"",
        "curl -d @x http://192.168.1.7/",
        "curl -d @x http://0.0.0.0:80",
        "curl -d @x http://[::1]:80/",
        "curl -d @x http://user:word@app.localhost/",
        "curl -d @x http://printer.local/",
        "curl -d @x https://site.test?a=b",
        "curl -d @x localhost:3000/a",
        "curl -d @./x http://localhost/ | python3 -c 'json.load(x)'",
        "nc 127.0.0.1 80",
    ] {
        assert!(!goes_out(command), "{command}");
    }
}
