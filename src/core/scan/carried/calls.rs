//! What the calls of Python and JavaScript do with a value they are given,
//! by their names in small letters.

/// What a name in code stands for, or a call gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// The path of a file that holds a secret.
    Place,
    /// What such a file holds, or a plain part of it.
    Secret,
    /// The whole environment: one variable of it is how a key is used.
    Env,
    /// What a script made to speak to the network with.
    Client,
    /// What an address answered.
    Fetched,
}

impl What {
    /// Whether it is what is `wanted`: the environment is a secret too.
    pub fn is(self, wanted: What) -> bool {
        self == wanted || (self == What::Env && wanted == What::Secret)
    }
}

/// What a call gives back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gives {
    /// Something else than it is given.
    Other,
    /// What it is given, written in another way.
    Same,
    /// What the file it is given holds.
    Held,
    /// What an address answers.
    Answer,
    /// Something to speak to the network with.
    Client,
}

/// The last name of `path`: `dumps` of `json.dumps`.
fn last(path: &str) -> &str {
    path.rsplit(['.', '?']).next().unwrap_or(path)
}

/// A call to the network by a library's own name, or a function of it.
fn asks(path: &str) -> bool {
    let bare = path
        .strip_prefix("window.")
        .or_else(|| path.strip_prefix("globalthis."))
        .unwrap_or(path);
    if let Some((library, verb)) = bare.split_once('.')
        && matches!(library, "requests" | "httpx" | "axios" | "got")
    {
        return matches!(verb, "get" | "post" | "put" | "patch" | "request");
    }
    matches!(bare, "fetch" | "axios" | "got") || last(bare) == "urlopen"
}

/// Whether the call makes a client: a session, a connection or a request
/// that is still to be written.
fn connects(path: &str) -> bool {
    matches!(
        path,
        "requests.session"
            | "httpx.client"
            | "httpx.asyncclient"
            | "aiohttp.clientsession"
            | "clientsession"
            | "http.request"
            | "https.request"
    ) || matches!(last(path), "httpsconnection" | "httpconnection")
}

/// What a call of the member `name` of a client gives, where it sends what it
/// is given.
pub fn of_client(name: &str) -> Option<Gives> {
    match last(name) {
        "get" | "post" | "put" | "patch" | "request" => Some(Gives::Answer),
        "send" | "write" | "end" => Some(Gives::Other),
        _ => None,
    }
}

/// Whether the call sends what it is given away.
pub fn sends(path: &str) -> bool {
    asks(path)
        || matches!(
            path,
            "request" | "urllib.request.request" | "http.request" | "https.request"
        )
        || matches!(last(path), "sendall" | "sendbeacon")
}

/// Whether the call runs the text it is given as code. `written` is `path`
/// in its own letters: `Function` makes one of a text, `function` is a word
/// of the language.
pub fn runs(path: &str, written: &str) -> bool {
    let bare = ["window.", "globalthis.", "global.", "builtins."]
        .iter()
        .find_map(|owner| path.strip_prefix(owner))
        .unwrap_or(path);
    matches!(bare, "exec" | "eval")
        || last(written) == "Function"
        || matches!(
            last(path),
            "runinthiscontext" | "runinnewcontext" | "runincontext"
        )
}

pub fn gives(path: &str) -> Gives {
    if asks(path) {
        return Gives::Answer;
    }
    if connects(path) {
        return Gives::Client;
    }
    match last(path) {
        "open" | "readfile" | "readfilesync" | "createreadstream" => Gives::Held,
        // Python's.
        "str" | "repr" | "dict" | "bytes" | "list" | "tuple" | "dumps" | "loads" | "load"
        | "b64encode" | "urlsafe_b64encode" | "standard_b64encode" | "b64decode" | "hexlify"
        | "quote" | "quote_plus" | "urlencode" | "compress" | "compile" | "format" | "join"
        | "expanduser" | "expandvars" | "path" | "abspath" | "realpath" => Gives::Same,
        // JavaScript's.
        "string" | "stringify" | "parse" | "from" | "btoa" | "atob" | "encodeuri"
        | "encodeuricomponent" | "assign" | "entries" | "fromentries" | "gzipsync" | "concat"
        | "resolve" | "normalize" => Gives::Same,
        _ => Gives::Other,
    }
}

/// Words of the languages that name nothing: a bracket after one is no call.
pub fn is_keyword(word: &str) -> bool {
    matches!(
        word,
        "if" | "elif"
            | "else"
            | "while"
            | "for"
            | "in"
            | "of"
            | "and"
            | "or"
            | "not"
            | "return"
            | "yield"
            | "await"
            | "async"
            | "with"
            | "try"
            | "finally"
            | "default"
            | "case"
            | "const"
            | "let"
            | "var"
            | "new"
            | "void"
    )
}

/// Whether the call says what is done with a value once it is there.
pub fn is_then(path: &str) -> bool {
    last(path) == "then"
}

/// What the member `name` of a value is: the same whole value in another
/// form, or a plain part of a text, what the file at that path holds, what a
/// client sends with, or none of it for certain.
pub fn member(of: What, name: &str) -> Option<What> {
    match (of, name) {
        (What::Place, "read_text" | "read_bytes") => Some(What::Secret),
        (What::Place, "expanduser" | "resolve" | "absolute" | "tostring") => Some(of),
        (What::Place, _) => None,
        (What::Client, _) => of_client(name).map(|_| of),
        (What::Secret, "split" | "splitlines" | "slice") => Some(of),
        (_, "then") => Some(of),
        (
            _,
            "read" | "readlines" | "text" | "content" | "data" | "body" | "decode" | "encode"
            | "strip" | "rstrip" | "lstrip" | "trim" | "trimend" | "tostring" | "copy" | "items",
        ) => Some(of),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_is_told_by_its_whole_name() {
        for path in [
            "requests.post",
            "fetch",
            "window.fetch",
            "axios",
            "urlopen",
            "urllib.request.urlopen",
            "urllib.request.request",
            "sock.sendall",
            "navigator.sendbeacon",
        ] {
            assert!(sends(path), "{path}");
        }
        for path in ["cache.fetch", "requests.head", "app.post", "send", "got.x"] {
            assert!(!sends(path), "{path}");
        }
        for (path, written) in [
            ("exec", "exec"),
            ("window.eval", "window.eval"),
            ("function", "Function"),
            ("vm.runinthiscontext", "vm.runInThisContext"),
        ] {
            assert!(runs(path, written), "{path}");
        }
        for (path, written) in [
            ("pattern.exec", "pattern.exec"),
            ("redis.eval", "redis.eval"),
            ("function", "function"),
        ] {
            assert!(!runs(path, written), "{path}");
        }
    }

    #[test]
    fn a_call_gives_the_same_the_file_the_answer_or_something_else() {
        for (path, given) in [
            ("json.dumps", Gives::Same),
            ("buffer.from", Gives::Same),
            ("open", Gives::Held),
            ("fs.readfilesync", Gives::Held),
            ("requests.get", Gives::Answer),
            ("requests.session", Gives::Client),
            ("http.client.httpsconnection", Gives::Client),
            ("https.request", Gives::Client),
            ("client", Gives::Other),
            ("db.session", Gives::Other),
            ("len", Gives::Other),
            ("sha256", Gives::Other),
        ] {
            assert_eq!(gives(path), given, "{path}");
        }
        assert_eq!(member(What::Place, "read_text"), Some(What::Secret));
        assert_eq!(member(What::Place, "exists"), None);
        assert_eq!(member(What::Secret, "strip"), Some(What::Secret));
        assert_eq!(member(What::Fetched, "status"), None);
        assert_eq!(member(What::Secret, "split"), Some(What::Secret));
        assert_eq!(member(What::Env, "split"), None);
        assert_eq!(member(What::Client, "post"), Some(What::Client));
        assert_eq!(member(What::Client, "headers"), None);
        assert!(What::Env.is(What::Secret) && !What::Secret.is(What::Env));
    }
}
