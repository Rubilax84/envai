//! What the files of a plugin lead to because a manifest says what they
//! are: the manifest itself, and the files of servers it names.

use super::super::checks::Hit;
use super::super::follow;
use super::super::manifest::{self, Inline, MOST, Plugin, SHARED};
use super::super::names::Folders;
use super::super::read::{self, Content};
use super::super::rules::{BROKEN_SERVERS, REMOTE_SERVER, STOPPED};
use super::super::servers::Servers;
use super::super::walk::Taken;
use super::super::{Finding, HITS, contextual, found_at, found_in, shown, whole};
use super::{Reading, Told, folders};

/// What a file that says what a plugin starts is told of by where it is no
/// text, as a server packed in one file is.
const PACKED: &str = "what a plugin's manifest names to be started";
/// The file the parts a manifest holds itself are read as written in: in
/// the plugin's own folder, as its files of servers are.
const OWN: &str = "plugin.json";

impl Told {
    pub(super) fn packed() -> Self {
        let mut told = Self::default();
        let excerpt = PACKED.to_owned();
        told.followed.unread.push(Hit { line: 0, excerpt });
        told
    }
}

impl Reading<'_> {
    /// Whether the file says what a plugin starts, or is what it starts: a
    /// manifest, or a file of hooks or of servers one names.
    pub(super) fn starts(&self, taken: &Taken) -> bool {
        let named = self.known.parts.of(taken.names());
        let is_manifest = !self.known.manifests.of(&taken.path).is_empty();
        is_manifest || named.runs || named.servers || named.languages
    }

    /// The manifest of `plugins`: the parts it names, and those it holds
    /// itself, told of under the SHA-256 of all of it.
    pub(super) fn manifest(
        &self,
        taken: &Taken,
        bytes: &[u8],
        plugins: &[Plugin],
        told: &mut Told,
    ) {
        let text = read::decoded(bytes);
        let read = manifest::read(plugins, &text);
        let sha256 = read::sha256(bytes);
        let mut tell = |rule, why: &str| {
            let found = whole(taken.path.clone(), rule, why, Some(sha256.clone()));
            told.findings.push(found);
        };
        if read.parts.too_many {
            let why = format!("names more than {MOST} parts, or is of more than {SHARED} plugins");
            tell(&STOPPED, &why);
        }
        if let Some(why) = &read.twice {
            tell(&BROKEN_SERVERS, why);
        }
        let mut remote: Vec<&String> = read.inline.iter().flat_map(|(_, it)| &it.remote).collect();
        remote.sort();
        remote.dedup();
        for address in remote.into_iter().take(HITS) {
            tell(&REMOTE_SERVER, &shown(address));
        }
        told.parts = read.parts;
        for (at, (root, inline)) in read.inline.iter().enumerate() {
            let own = root.join(OWN);
            let runs = follow::run(&own, &text, &inline.commands, self.bases);
            told.followed.also(runs);
            let starts =
                follow::servers(&Folders::alone(&own), &inline.servers.commands, self.bases);
            told.followed.also(starts);
            // Of several plugins with one manifest, told of once.
            if !read.inline[..at].iter().any(|(_, told)| told == inline) {
                told.findings.extend(held(taken, inline, &sha256));
            }
        }
    }

    /// A file of any name a manifest names as one of `servers`: what they
    /// start is followed and told of too, under the SHA-256 of the whole
    /// file, as a person trusts it.
    pub(super) fn servers_named(
        &self,
        taken: &Taken,
        bytes: &[u8],
        servers: Result<Servers, String>,
        told: &mut Told,
    ) {
        let path = &taken.path;
        let sha256 = read::sha256(bytes);
        let servers = match servers {
            Ok(servers) => Servers { sha256, ..servers },
            Err(why) => {
                let broken = whole(path.clone(), &BROKEN_SERVERS, &why, Some(sha256));
                return told.findings.push(broken);
            }
        };
        let folders = folders(taken, servers.lines.len());
        told.many |= folders.more;
        let followed = follow::servers(&folders, &servers.commands, self.bases);
        told.followed.also(followed);
        let (found, _) = found_in(taken, Content::Servers(servers), None, None);
        told.findings.extend(found);
    }
}

/// What the rules find in the servers and the pages a manifest holds
/// itself; at no line, as theirs are not the file's.
fn held(taken: &Taken, inline: &Inline, sha256: &str) -> Vec<Finding> {
    let servers = Servers {
        sha256: sha256.to_owned(),
        ..inline.servers.clone()
    };
    let (mut found, _) = found_in(taken, Content::Servers(servers), None, None);
    let mut pages = found_at(taken, contextual(&inline.pages, true, None), sha256);
    pages.iter_mut().for_each(|found| found.line = 0);
    found.append(&mut pages);
    found
}
