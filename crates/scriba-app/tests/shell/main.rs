//! A janela principal numa tela de mentira, sobre um vault temporário.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext};
use scriba_app::app;
use scriba_app::commands::shell::{Commands, rebind};
use scriba_app::editor::EditorMode;
use scriba_app::i18n::{Lang, t_in};
use scriba_app::settings::{PaneSession, Settings, VaultSession};
use scriba_app::single_instance::Request;
use scriba_app::views::{
    CALENDAR_VIEW, REPORT_VIEW, TASKS_VIEW, host, timers, tracking, vault_scan,
};
use scriba_app::workspace::note_view::NoteMode;
use scriba_app::workspace::panels::{Placement, VaultMode, views};
use scriba_core::vault::TreeSort;
use scriba_shell::testing::{self, *};
use tempfile::TempDir;

mod agent_changes;
mod agents;
mod bars;
mod bases;
mod commands;
mod complete;
mod exclusion;
mod export;
mod external;
mod file_kinds;
mod folds;
mod launch;
mod links;
mod mcp_process;
mod mentions;
mod navigation;
mod outgoing;
mod palette;
mod pane_header;
mod paste;
mod pinned;
mod plugins;
mod preview;
mod properties;
mod query_blocks;
mod refactor;
mod settings_search;
mod status;
mod tabs;
mod theme;
mod title;
mod vault;
mod workspaces;

fn open<'a>(
    cx: &'a mut TestAppContext,
    settings: Settings,
    folder: &Path,
) -> (Shell, &'a mut VisualTestContext) {
    testing::open(cx, scriba_app::init, settings, folder)
}

fn launch_with(
    cx: &mut TestAppContext,
    settings: Settings,
    request: Request,
) -> (Shell, &mut VisualTestContext) {
    testing::launch_with(cx, scriba_app::init, settings, request)
}

fn launch(cx: &mut TestAppContext, path: PathBuf) -> (Shell, &mut VisualTestContext) {
    launch_request(cx, Request::Open(path))
}

fn launch_request(cx: &mut TestAppContext, request: Request) -> (Shell, &mut VisualTestContext) {
    launch_with(cx, pt_br_settings(), request)
}

/// A barra de estado com todos os itens, também o tempo de leitura, que vem desligado.
fn with_reading_time() -> Settings {
    let items = [
        "saved",
        "workspace",
        "indicators",
        "cursor",
        "words",
        "reading_time",
        "backlinks",
    ];
    Settings {
        status_bar: Some(items.map(String::from).to_vec()),
        ..Settings::default()
    }
}
