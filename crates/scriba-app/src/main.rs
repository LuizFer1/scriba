#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use scriba_app::app::{self, Launch};
use scriba_app::update;

fn main() {
    // Para scripts e para conferir uma instalação; não abre janela.
    if std::env::args_os().skip(1).any(|arg| arg == "--version") {
        println!("scriba {}", update::version());
        return;
    }
    let cwd = std::env::current_dir().unwrap_or_default();
    app::run(Launch::from_args(std::env::args_os().skip(1), &cwd));
}
