//! `envai ls-remote`: the newest of each program envai installs.

use anyhow::Result;

use super::app::App;
use super::show;
use crate::core::codeglance::crates::CratesIo;
use crate::core::newest::Newest;
use crate::core::npm::NpmRegistry;
use crate::core::program::{Program, Tool};
use crate::core::remote::{self, Here, Published};

pub fn run(app: &App, program: Option<&str>) -> Result<()> {
    let programs = match program {
        Some(name) => vec![Program::named(name)?],
        None => remote::every()?,
    };
    let npm = |package| Box::new(NpmRegistry::of(package)) as Box<dyn Newest>;
    let installer = app.installer()?;
    let published = Published {
        claude: installer.releases.source,
        npm: &npm,
        codeglance: &CratesIo::default(),
    };
    let path = std::env::var_os("PATH");
    let installed = |tool: Tool| tool.found(path.clone(), app.home()).is_some();
    let here = Here {
        claudes: &show::claudes(app)?,
        installed: &installed,
    };
    println!("{}", remote::listing(&programs, &published, &here));
    Ok(())
}
