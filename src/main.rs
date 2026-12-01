use clap::Parser;
use envai::commands::{self, Cli};
use envai::ui;

fn main() {
    ui::theme::install();
    if let Err(error) = commands::dispatch(Cli::parse()) {
        ui::theme::print_error(&error);
        std::process::exit(1);
    }
}
