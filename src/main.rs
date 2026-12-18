use envai::commands;
use envai::ui;

fn main() {
    ui::theme::install();
    if let Err(error) = commands::dispatch(commands::parse()) {
        ui::theme::print_error(&error);
        std::process::exit(1);
    }
}
