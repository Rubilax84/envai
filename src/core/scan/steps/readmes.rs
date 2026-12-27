//! What the files read say of a plugin's README that shows a dangerous
//! command: gathered once all are read, from the bytes kept of them, and
//! only where there is such a README. Each file is looked at once.

mod named;

use std::collections::BTreeSet;
use std::ops::Bound;
use std::path::Path;

use super::super::follow;
use super::super::manifest::Manifests;
use super::super::read::{self, Raw};
use super::super::readme::{self, Doubt, Readmes};
use super::super::rules::{self, SKIPPED, STOPPED, Severity, TOO_DEEP, UNREADABLE};
use super::super::rules::{BROKEN_SERVERS, RUNS_UNREAD, STATE_AS_TEXT};
use super::super::ties::Ties;
use super::super::walk::{Kind, Taken};
use super::super::{Finding, fold, in_order, inspected, servers};
use super::{Kept, Led};

/// All that a scan knows at its end.
pub struct Looked<'a> {
    pub findings: &'a [Finding],
    pub kept: &'a Kept,
    pub manifests: &'a Manifests,
    pub ties: &'a Ties,
    pub led: &'a Led,
}

impl Looked<'_> {
    pub fn readmes(&self) -> Readmes {
        let mut readmes = Readmes::new(self.findings.iter().any(is_cut));
        // Told whether or not it was read here: a scan of another profile
        // may find what is in it.
        let ties = self.ties.each().map(|(to, _)| to);
        for root in ties.chain(self.led.named()).filter_map(readme::plugin_of) {
            readmes.note(root).insert(Doubt::Led);
        }
        let shown = self.findings.iter().filter(|found| {
            found.rule.severity == Severity::Danger && readme::is_command(found.rule.id)
        });
        let roots: BTreeSet<&Path> = shown.filter_map(|it| readme::plugin_of(&it.file)).collect();
        if roots.is_empty() {
            return readmes;
        }
        roots.iter().for_each(|root| {
            readmes.note(root);
        });
        for found in self.findings {
            self.of_finding(found, &roots, &mut readmes);
        }
        for (to, by) in self.ties.each() {
            for root in around(&roots, by).filter(|root| !to.starts_with(root)) {
                readmes.note(root).insert(Doubt::LeadsOut);
            }
        }
        let kept: Vec<_> = self.kept.files().collect();
        for root in named::outside(&kept, &roots) {
            readmes.keep_back(root);
        }
        let files: Vec<File> = kept.into_iter().map(|it| File::of(it, &roots)).collect();
        for file in &files {
            self.of_names(file, &roots, &mut readmes);
        }
        of_texts(&files, &mut readmes);
        readmes
    }

    /// What `found` says against the plugins it is told of: a folder above
    /// one that was not read is of each in it.
    fn of_finding(&self, found: &Finding, roots: &BTreeSet<&Path>, readmes: &mut Readmes) {
        if is_unread(found) {
            let below = roots.range::<Path, _>((Bound::Included(&*found.file), Bound::Unbounded));
            let below = below.take_while(|root| root.starts_with(&found.file));
            for root in below.copied().chain(around(roots, &found.file)) {
                readmes.note(root).insert(Doubt::Unread);
            }
        }
        if readme::is_grave(found.rule) {
            around(roots, &found.file).for_each(|root| readmes.keep_back(root));
        }
        if let Some(root) = readme::plugin_of(&found.file)
            && roots.contains(root)
            && says_more(found)
        {
            readmes.note(root).insert(Doubt::SaysMore);
        }
    }

    /// What the names of `file` say: it may be the README itself, or the
    /// manifest of the plugin.
    fn of_names(&self, file: &File, roots: &BTreeSet<&Path>, readmes: &mut Readmes) {
        let taken = file.taken;
        for plugin in self.manifests.of(&taken.path) {
            if roots.contains(plugin.root.as_path()) && gives_root(file.raw) {
                readmes.note(&plugin.root).insert(Doubt::Manifest);
            }
        }
        let has_other_name = !taken.named.names.is_empty() || taken.named.more;
        if let Some(root) = file.readme_of.filter(|_| has_other_name) {
            readmes.note(root).insert(Doubt::Linked);
        }
    }
}

/// A file read, and the plugins it is in.
struct File<'a> {
    taken: &'a Taken,
    raw: Option<&'a Raw>,
    /// The plugin whose README it is.
    readme_of: Option<&'a Path>,
    /// The others it is in, by any of its names.
    within: BTreeSet<&'a Path>,
}

impl<'a> File<'a> {
    fn of((taken, raw): (&'a Taken, Option<&'a Raw>), roots: &BTreeSet<&'a Path>) -> Self {
        let readme_of = readme::plugin_of(&taken.path).filter(|root| roots.contains(root));
        let mut within: BTreeSet<&Path> = match taken.named.more {
            true => roots.clone(),
            false => taken.names().flat_map(|it| around(roots, it)).collect(),
        };
        readme_of.iter().for_each(|root| {
            within.remove(root);
        });
        Self {
            taken,
            raw,
            readme_of,
            within,
        }
    }
}

/// What the texts of `files` say against the plugins they are in, each read
/// once and several at a time.
fn of_texts(files: &[File], readmes: &mut Readmes) {
    let files = files.iter().filter(|file| !file.within.is_empty());
    let files: Vec<&File> = files.collect();
    let doubts = in_order(&files, inspected::threads(), |file| {
        of_content(file.taken, file.raw)
    });
    for (file, doubt) in files.iter().zip(doubts) {
        for root in &file.within {
            readmes.note(root).extend(doubt);
        }
    }
}

/// Why an agent that reads the file `taken` may come to the README, or it
/// cannot be told.
fn of_content(taken: &Taken, raw: Option<&Raw>) -> Option<Doubt> {
    let Some(Raw::Whole(bytes)) = raw else {
        return match raw {
            Some(Raw::Start(start)) if is_picture(taken, start) => None,
            _ => Some(Doubt::Unread),
        };
    };
    if !read::is_text(bytes) {
        return (!is_picture(taken, bytes)).then_some(Doubt::Unread);
    }
    let json = taken.path.extension().is_some_and(|it| it == "json");
    let page = taken.kind() == Kind::Markup;
    readme::doubt_in(&read::decoded(bytes), page, json)
}

/// Whether the manifest read as `raw` gives an agent the plugin's folder;
/// one that is no JSON may.
fn gives_root(raw: Option<&Raw>) -> bool {
    let Some(Raw::Whole(bytes) | Raw::Entry(bytes)) = raw else {
        return true;
    };
    serde_json::from_slice(bytes).map_or(true, |it| readme::gives_root(&it))
}

/// Each folder among `roots` that `path` is in: a plugin may hold another.
fn around<'a>(roots: &BTreeSet<&'a Path>, path: &Path) -> impl Iterator<Item = &'a Path> {
    path.ancestors()
        .filter_map(|above| roots.get(above).copied())
}

/// Whether the scan as a whole did not go to its end: some of what it told
/// of is told of a few files only, whichever they are. Settings that could
/// not be read may name anything.
fn is_cut(found: &Finding) -> bool {
    let whole = [&STOPPED, &TOO_DEEP, &rules::NOT_ALL_LISTED];
    let settings = follow::settings(&found.file) || servers::is_config(&found.file);
    whole.iter().any(|rule| rule.id == found.rule.id) || settings && is_unread(found)
}

/// Whether something was not read, or not through.
fn is_unread(found: &Finding) -> bool {
    let unread = [
        &UNREADABLE,
        &SKIPPED,
        &RUNS_UNREAD,
        &BROKEN_SERVERS,
        &STATE_AS_TEXT,
    ];
    rules::is_unread(found.rule) || unread.iter().any(|rule| rule.id == found.rule.id)
}

/// Whether `found` in a README is more than a command shown to a person.
fn says_more(found: &Finding) -> bool {
    let is_command = match found.rule.severity {
        Severity::Danger => readme::is_command(found.rule.id),
        Severity::Caution => readme::is_command_caution(found.rule.id),
    };
    !is_command || found.excerpt.starts_with(fold::DISGUISED)
}

/// Whether it only shows, by its name and by how it starts.
fn is_picture(taken: &Taken, start: &[u8]) -> bool {
    taken.kind() == Kind::Other && read::is_shown(start)
}

#[cfg(test)]
mod tests;
