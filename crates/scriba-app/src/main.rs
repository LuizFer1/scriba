#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use scriba_app::app::{self, Launch};

fn main() {
    let cwd = std::env::current_dir().unwrap_or_default();
    app::run(Launch::from_args(std::env::args_os().skip(1), &cwd));
}
