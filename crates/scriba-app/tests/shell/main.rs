//! A janela principal numa tela de mentira, sobre um vault temporário.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext};
use scriba_app::app::{self, Launch};
use scriba_app::commands::shell::{Commands, rebind};
use scriba_app::editor::EditorMode;
use scriba_app::i18n::{Lang, t_in};
use scriba_app::settings::{LanguageChoice, PaneSession, Settings, VaultSession};
use scriba_app::single_instance::Request;
use scriba_app::views::{
    CALENDAR_VIEW, REPORT_VIEW, TASKS_VIEW, host, timers, tracking, vault_scan,
};
use scriba_app::workspace::Workspace;
use scriba_app::workspace::note_view::NoteMode;
use scriba_app::workspace::panels::{Placement, VaultMode, views};
use scriba_core::vault::TreeSort;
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

type Shell = Entity<Workspace>;

fn settle(cx: &mut VisualTestContext) {
    // Alguns passos se encadeiam: diálogo, foco adiado, comando adiado.
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    cx.run_until_parked();
}

fn keys(cx: &mut VisualTestContext, keystrokes: &str) {
    cx.simulate_keystrokes(keystrokes);
    settle(cx);
}

fn type_text(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    settle(cx);
}

fn run_from_palette(cx: &mut VisualTestContext, title_key: &str) {
    keys(cx, "ctrl-p");
    type_text(cx, &scriba_app::i18n::t(title_key));
    // A lista filtrada precisa estar pronta antes do Enter.
    settle(cx);
    keys(cx, "enter");
    settle(cx);
}

fn wait(cx: &mut VisualTestContext, seconds: u64) {
    cx.executor().advance_clock(Duration::from_secs(seconds));
    settle(cx);
}

fn vault(notes: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, content) in notes {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    dir
}

fn open<'a>(
    cx: &'a mut TestAppContext,
    mut settings: Settings,
    folder: &Path,
) -> (Shell, &'a mut VisualTestContext) {
    // O vigia de arquivos avisa de outra thread.
    cx.executor().allow_parking();
    // O idioma é global: fixá-lo evita que a máquina do teste mude o resultado.
    settings.appearance.language = LanguageChoice::PtBr;
    cx.update(|cx| {
        gpui_kit::init(cx);
        scriba_app::init(cx, settings, None);
    });
    let slot: Rc<RefCell<Option<Shell>>> = Rc::default();
    let out = slot.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *out.borrow_mut() = Some(workspace.clone());
        gpui_kit::base::Root::new(workspace, window, cx)
    });
    let shell = slot.borrow().clone().unwrap();
    let folder = folder.to_owned();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&folder, window, cx));
    });
    settle(cx);
    (shell, cx)
}

/// A janela como o aplicativo a abre, com o que veio da linha de comando.
fn pt_br_settings() -> Settings {
    let mut settings = Settings::default();
    settings.appearance.language = LanguageChoice::PtBr;
    settings
}

fn launch(cx: &mut TestAppContext, path: PathBuf) -> (Shell, &mut VisualTestContext) {
    launch_request(cx, Request::Open(path))
}

fn launch_request(cx: &mut TestAppContext, request: Request) -> (Shell, &mut VisualTestContext) {
    launch_with(cx, pt_br_settings(), request)
}

fn launch_with(
    cx: &mut TestAppContext,
    settings: Settings,
    request: Request,
) -> (Shell, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        scriba_app::init(cx, settings, None);
    });
    let slot: Rc<RefCell<Option<Shell>>> = Rc::default();
    let out = slot.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let launch = Launch {
            request: Some(request),
        };
        let workspace = cx.new(|cx| Workspace::launch(launch, window, cx));
        *out.borrow_mut() = Some(workspace.clone());
        gpui_kit::base::Root::new(workspace, window, cx)
    });
    settle(cx);
    let shell = slot.borrow().clone().unwrap();
    (shell, cx)
}

fn open_note(shell: &Shell, cx: &mut VisualTestContext, path: &str) {
    let path = scriba_core::vault::VaultPath::new(path).unwrap();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(cx);
}

fn refresh(shell: &Shell, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.refresh_from_disk(window, cx));
    });
    settle(cx);
}

fn tabs(shell: &Shell, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |shell, _| {
        shell
            .open_notes()
            .iter()
            .map(|path| path.as_str().to_owned())
            .collect()
    })
}

fn active(shell: &Shell, cx: &mut VisualTestContext) -> Option<String> {
    shell.read_with(cx, |shell, _| {
        shell.active_path().map(|path| path.as_str().to_owned())
    })
}

fn has_dialog(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.has_active_dialog(cx))
}

fn content(dir: &TempDir, path: &str) -> String {
    std::fs::read_to_string(dir.path().join(path)).unwrap()
}

fn manual_save() -> Settings {
    Settings {
        autosave: false,
        ..Settings::default()
    }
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

fn vault_path(path: &str) -> scriba_core::vault::VaultPath {
    scriba_core::vault::VaultPath::new(path).unwrap()
}

fn on_shell(
    shell: &Shell,
    cx: &mut VisualTestContext,
    run: impl FnOnce(&mut Workspace, &mut gpui_kit::Window, &mut gpui_kit::Context<Workspace>),
) {
    cx.update(|window, cx| shell.update(cx, |shell, cx| run(shell, window, cx)));
    settle(cx);
}

/// Clica no texto que começa em `needle` na nota em foco.
fn click_text(shell: &Shell, cx: &mut VisualTestContext, needle: &str, modifiers: Modifiers) {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let bounds = editor.read_with(cx, |editor, _| {
        let at = editor.text().find(needle).unwrap();
        editor.bounds_for_offset(at).unwrap()
    });
    let position = gpui_kit::point(bounds.origin.x + gpui_kit::px(4.), bounds.center().y);
    cx.simulate_click(position, modifiers);
    settle(cx);
}

fn rename(shell: &Shell, cx: &mut VisualTestContext, path: &str, name: &str, is_dir: bool) {
    let path = scriba_core::vault::VaultPath::new(path).unwrap();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.prompt_rename(path, is_dir, window, cx)
        });
    });
    settle(cx);
    // O nome sugerido vem selecionado.
    type_text(cx, name);
    keys(cx, "enter");
}

fn find_open(shell: &Shell, cx: &mut VisualTestContext) -> bool {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| editor.find_status().is_some())
}

/// O topo do texto `needle` na nota ativa.
fn top_of(shell: &Shell, cx: &mut VisualTestContext, needle: &str) -> f32 {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let bounds = editor.read_with(cx, |editor, _| {
        editor.bounds_for_offset(editor.text().find(needle).unwrap())
    });
    f32::from(bounds.expect("trecho desenhado").origin.y)
}
