use std::cell::RefCell;
use std::io::IsTerminal;

use cliclack::ProgressBar;

use crate::core::install::{InstallProgress, Origin};
use crate::core::os::THIS_COMPUTER;
use crate::core::release::Version;

/// A download bar, or a spinner when the Claude is already on this Mac.
#[derive(Default)]
pub struct InstallBar {
    bar: RefCell<Option<ProgressBar>>,
}

impl InstallBar {
    pub fn finish(&self, message: &str, say: impl FnOnce(&str)) {
        match self.bar.take() {
            Some(bar) => bar.stop(message),
            None => say(message),
        }
    }

    pub fn fail(&self, message: &str) {
        if let Some(bar) = self.bar.take() {
            bar.error(message);
        }
    }
}

impl InstallProgress for InstallBar {
    fn found(&self, version: &Version, origin: Origin, size: u64) {
        if !std::io::stdout().is_terminal() {
            return;
        }
        let (bar, message) = match origin {
            Origin::Download => (
                cliclack::progress_bar(size).with_download_template(),
                format!("Downloading Claude {version}"),
            ),
            Origin::OnThisMac | Origin::Cache => (
                cliclack::spinner(),
                format!("Installing Claude {version} from {THIS_COMPUTER}"),
            ),
        };
        bar.start(message);
        self.bar.replace(Some(bar));
    }

    fn downloaded(&self, bytes: u64) {
        if let Some(bar) = &*self.bar.borrow() {
            bar.inc(bytes);
        }
    }
}
