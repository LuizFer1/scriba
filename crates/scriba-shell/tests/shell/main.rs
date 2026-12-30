//! A janela principal numa tela de mentira, sobre um vault temporário, sem
//! nenhum plugin.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{App, Entity, Modifiers, TestAppContext, VisualTestContext};
use scriba_shell::app;
use scriba_shell::settings::Settings;
use scriba_shell::single_instance::Request;
use scriba_shell::testing::{self, *};
use scriba_shell::workspace::note_view::NoteMode;
use scriba_shell::workspace::panels::{Placement, VaultMode, views};
use tempfile::TempDir;

mod agent_changes;
mod arrivals;
mod complete;
mod exiting;
mod folds;
mod guests;
mod launch;
mod lifecycle;
mod links;
mod navigation;
mod needs;
mod paste;
mod pinned;
mod refactor;
mod tabs;
mod theme;
mod title;
mod zero_plugins;

fn init(cx: &mut App, settings: Settings, dir: Option<PathBuf>) {
    app::init(cx, settings, dir, &[]);
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    settings: Settings,
    folder: &Path,
) -> (Shell, &'a mut VisualTestContext) {
    testing::open(cx, init, settings, folder)
}

fn launch_with(
    cx: &mut TestAppContext,
    settings: Settings,
    request: Request,
) -> (Shell, &mut VisualTestContext) {
    testing::launch_with(cx, init, settings, request)
}

fn launch(cx: &mut TestAppContext, path: PathBuf) -> (Shell, &mut VisualTestContext) {
    launch_request(cx, Request::Open(path))
}

fn launch_request(cx: &mut TestAppContext, request: Request) -> (Shell, &mut VisualTestContext) {
    launch_with(cx, pt_br_settings(), request)
}
