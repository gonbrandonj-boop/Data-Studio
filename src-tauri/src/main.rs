// Prevents an additional console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// Any argument runs the headless `--self-check` (unknown input exits 2) and exits with its code before anything of the
/// application starts; with no argument, or one `.sah` or `.patch` file to open, the GUI.
fn main() {
    if let Some(code) = data_studio_lib::cli::main_from_args(std::env::args_os()) {
        std::process::exit(code);
    }
    data_studio_lib::run();
}
