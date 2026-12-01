use clap::Parser;
use claude_nest::commands::{self, Cli};
use claude_nest::ui;

fn main() {
    ui::theme::install();
    if let Err(error) = commands::dispatch(Cli::parse()) {
        ui::theme::print_error(&error);
        std::process::exit(1);
    }
}
