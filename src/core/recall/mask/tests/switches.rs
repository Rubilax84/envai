use crate::core::recall::mask::mask;

#[test]
fn masks_the_password_after_the_colon_of_curls_user() {
    for (line, shown) in [
        (
            "curl -u alice:hunter2xyz https://x",
            "curl -u alice:[masked] https://x",
        ),
        (
            "curl --user alice:pw https://x",
            "curl --user alice:[masked] https://x",
        ),
        ("curl --user=alice:pw", "curl --user=alice:[masked]"),
        ("curl -u 'alice:p w' x", "curl -u 'alice:[masked]' x"),
        (
            "sudo /usr/bin/curl -s -u a:b",
            "sudo /usr/bin/curl -s -u a:[masked]",
        ),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
}

#[test]
fn leaves_a_user_without_a_password_or_given_to_another_program() {
    for plain in [
        "curl -u alice https://x",
        "curl -u alice: https://x",
        "curl -u 'alice' x",
        "docker run --user 1000:1000 img",
        "ps -u root:x",
        "curl -ualice:pw",
        "curl -u -H:x url",
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn masks_the_password_switches_of_az_redis_and_sshpass() {
    for (line, shown) in [
        ("az login -u me -p hunter2xyz", "az login -u me -p [masked]"),
        (
            "az login --password hunter2xyz",
            "az login --password [masked]",
        ),
        (
            "redis-cli -h db -a hunter2xyz ping",
            "redis-cli -h db -a [masked] ping",
        ),
        (
            "sshpass -p hunter2xyz ssh host",
            "sshpass -p [masked] ssh host",
        ),
        (
            "sshpass -phunter2xyz ssh host",
            "sshpass -p[masked] ssh host",
        ),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
}

#[test]
fn leaves_those_switches_elsewhere() {
    for plain in [
        "az group list -p x",
        "az -p x",
        "ls -a dir",
        "redis-cli -a -h",
        "ssh -p 2222 host",
        "redis-cli -ax",
    ] {
        assert_eq!(mask(plain), plain);
    }
}

#[test]
fn masks_what_aws_configure_sets_as_a_secret() {
    for (line, shown) in [
        (
            "aws configure set aws_secret_access_key abcDEF123/xyz",
            "aws configure set aws_secret_access_key [masked]",
        ),
        (
            "aws configure set aws_session_token FwoGZXIvYXdz",
            "aws configure set aws_session_token [masked]",
        ),
    ] {
        assert_eq!(mask(line), shown, "{line}");
    }
    for plain in [
        "aws configure set region eu-west-1",
        "aws configure get aws_secret_access_key x",
        "echo aws_secret_access_key x",
        "aws configure set aws_secret_access_key_id x",
    ] {
        assert_eq!(mask(plain), plain);
    }
}
