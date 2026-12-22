use envai::commands;
use envai::ui;

fn main() {
    commands::closed_pipe::quietly(|| {
        ui::theme::install();
        if let Err(error) = commands::dispatch(commands::parse()) {
            ui::theme::print_error(&error);
            std::process::exit(1);
        }
    });
}
