//! What stands at the paths one file names. A path is asked of the disk
//! once, however many lines name it: nearly all the time a scan of hostile
//! text took went to asking for the same few files again. No more than
//! `MOST` paths are asked for, and that there are more is told.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use super::itself;
use super::names::{self, Link};
use super::read;

/// The most paths looked for that one file names.
pub const MOST: usize = 2_000;

/// What stands at a path.
#[derive(Debug, PartialEq, Eq)]
pub struct Stands {
    pub real: PathBuf,
    pub is: Is,
    /// The link it is named through, if it is through one.
    pub link: Option<Link>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Is {
    File,
    Folder,
    /// A pipe, a socket or a device.
    Other,
}

/// A file as a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    /// It is none: text whose first line names what runs it.
    No,
    /// None either, and names nothing: a shell given its path runs it.
    Bare,
    /// The envai that is reading.
    Itself,
    Other,
}

/// The disk, as one file asks for it.
#[derive(Debug, Default)]
pub struct Disk {
    named: RefCell<HashMap<PathBuf, Option<Rc<Stands>>>>,
    folders: RefCell<HashMap<PathBuf, Option<Rc<Path>>>>,
    plugins: RefCell<HashMap<PathBuf, Option<Rc<Path>>>>,
    programs: RefCell<HashMap<PathBuf, Program>>,
    more: Cell<bool>,
}

impl Disk {
    /// What stands at `path`, which the text names; nothing where it names
    /// too many.
    pub fn at(&self, path: &Path) -> Option<Rc<Stands>> {
        let mut named = self.named.borrow_mut();
        if let Some(known) = named.get(path) {
            return known.clone();
        }
        if named.len() == MOST {
            self.more.set(true);
            return None;
        }
        let stands = self.stands(path).map(Rc::new);
        named.insert(path.to_path_buf(), stands.clone());
        stands
    }

    /// Whether the text names more than was looked for.
    pub fn more(&self) -> bool {
        self.more.get()
    }

    /// The real path of a folder the names start from or lead through;
    /// none where nothing is there.
    pub fn real(&self, folder: &Path) -> Option<Rc<Path>> {
        remembered(&self.folders, folder, |folder| folder.canonicalize().ok())
    }

    /// The folder of the plugin the file named `file` is in.
    pub fn plugin_root(&self, file: &Path) -> Option<Rc<Path>> {
        remembered(&self.plugins, file, names::plugin_root)
    }

    /// Whether the file at the real path `real` is a program.
    pub fn program(&self, real: &Path) -> Program {
        if let Some(known) = self.programs.borrow().get(real) {
            return *known;
        }
        let program = match read::start(real) {
            start if !read::is_program(&start) => match read::names_runner(&start) {
                true => Program::No,
                false => Program::Bare,
            },
            _ if itself::is(real) => Program::Itself,
            _ => Program::Other,
        };
        self.programs
            .borrow_mut()
            .insert(real.to_path_buf(), program);
        program
    }

    fn stands(&self, path: &Path) -> Option<Stands> {
        // Of what is not there this is told in one question, where a real
        // path takes one for each folder above.
        let found = path.metadata().ok()?;
        let real = path.canonicalize().ok()?;
        let is = match (found.is_file(), found.is_dir()) {
            (true, _) => Is::File,
            (_, true) => Is::Folder,
            _ => Is::Other,
        };
        let link = names::link_by(path, &real, |folder| self.real(folder));
        Some(Stands { real, is, link })
    }
}

fn remembered(
    known: &RefCell<HashMap<PathBuf, Option<Rc<Path>>>>,
    path: &Path,
    ask: impl Fn(&Path) -> Option<PathBuf>,
) -> Option<Rc<Path>> {
    if let Some(known) = known.borrow().get(path) {
        return known.clone();
    }
    let found: Option<Rc<Path>> = ask(path).map(Into::into);
    known.borrow_mut().insert(path.to_path_buf(), found.clone());
    found
}

#[cfg(test)]
mod tests;
