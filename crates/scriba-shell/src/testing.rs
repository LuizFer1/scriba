//! Apoio dos testes de janela: uma tela de mentira sobre um vault temporário.
//! Só existe com o recurso `test-support`.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{App, AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext};
use scriba_core::vault::VaultPath;
use tempfile::TempDir;

use crate::app::Launch;
use crate::settings::{LanguageChoice, Settings};
use crate::single_instance::Request;
use crate::workspace::Workspace;

/// Quem inicia o aplicativo: cada crate de teste entrega o seu, com os plugins.
pub type Init = fn(&mut App, Settings, Option<PathBuf>);

pub type Shell = Entity<Workspace>;

pub fn settle(cx: &mut VisualTestContext) {
    // Alguns passos se encadeiam: diálogo, foco adiado, comando adiado.
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    cx.run_until_parked();
}

pub fn keys(cx: &mut VisualTestContext, keystrokes: &str) {
    cx.simulate_keystrokes(keystrokes);
    settle(cx);
}

pub fn type_text(cx: &mut VisualTestContext, text: &str) {
    cx.simulate_input(text);
    settle(cx);
}

pub fn run_from_palette(cx: &mut VisualTestContext, title_key: &str) {
    keys(cx, "ctrl-p");
    type_text(cx, &crate::i18n::t(title_key));
    // A lista filtrada precisa estar pronta antes do Enter.
    settle(cx);
    keys(cx, "enter");
    settle(cx);
}

pub fn wait(cx: &mut VisualTestContext, seconds: u64) {
    cx.executor().advance_clock(Duration::from_secs(seconds));
    settle(cx);
}

pub fn vault(notes: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, content) in notes {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    dir
}

pub fn open<'a>(
    cx: &'a mut TestAppContext,
    init: Init,
    mut settings: Settings,
    folder: &Path,
) -> (Shell, &'a mut VisualTestContext) {
    // O vigia de arquivos avisa de outra thread.
    cx.executor().allow_parking();
    // O idioma é global: fixá-lo evita que a máquina do teste mude o resultado.
    settings.appearance.language = LanguageChoice::PtBr;
    cx.update(|cx| {
        gpui_kit::init(cx);
        init(cx, settings, None);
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

pub fn pt_br_settings() -> Settings {
    let mut settings = Settings::default();
    settings.appearance.language = LanguageChoice::PtBr;
    settings
}

/// A janela como o aplicativo a abre, com o que veio da linha de comando.
pub fn launch_with(
    cx: &mut TestAppContext,
    init: Init,
    settings: Settings,
    request: Request,
) -> (Shell, &mut VisualTestContext) {
    cx.executor().allow_parking();
    cx.update(|cx| {
        gpui_kit::init(cx);
        init(cx, settings, None);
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

pub fn open_note(shell: &Shell, cx: &mut VisualTestContext, path: &str) {
    let path = VaultPath::new(path).unwrap();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(cx);
}

pub fn refresh(shell: &Shell, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.refresh_from_disk(window, cx));
    });
    settle(cx);
}

pub fn tabs(shell: &Shell, cx: &mut VisualTestContext) -> Vec<String> {
    shell.read_with(cx, |shell, _| {
        shell
            .open_notes()
            .iter()
            .map(|path| path.as_str().to_owned())
            .collect()
    })
}

pub fn active(shell: &Shell, cx: &mut VisualTestContext) -> Option<String> {
    shell.read_with(cx, |shell, _| {
        shell.active_path().map(|path| path.as_str().to_owned())
    })
}

pub fn has_dialog(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.has_active_dialog(cx))
}

pub fn content(dir: &TempDir, path: &str) -> String {
    std::fs::read_to_string(dir.path().join(path)).unwrap()
}

pub fn manual_save() -> Settings {
    Settings {
        autosave: false,
        ..Settings::default()
    }
}

pub fn vault_path(path: &str) -> VaultPath {
    VaultPath::new(path).unwrap()
}

pub fn on_shell(
    shell: &Shell,
    cx: &mut VisualTestContext,
    run: impl FnOnce(&mut Workspace, &mut gpui_kit::Window, &mut gpui_kit::Context<Workspace>),
) {
    cx.update(|window, cx| shell.update(cx, |shell, cx| run(shell, window, cx)));
    settle(cx);
}

/// Clica no texto que começa em `needle` na nota em foco.
pub fn click_text(shell: &Shell, cx: &mut VisualTestContext, needle: &str, modifiers: Modifiers) {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let bounds = editor.read_with(cx, |editor, _| {
        let at = editor.text().find(needle).unwrap();
        editor.bounds_for_offset(at).unwrap()
    });
    let position = gpui_kit::point(bounds.origin.x + gpui_kit::px(4.), bounds.center().y);
    cx.simulate_click(position, modifiers);
    settle(cx);
}

pub fn rename(shell: &Shell, cx: &mut VisualTestContext, path: &str, name: &str, is_dir: bool) {
    let path = VaultPath::new(path).unwrap();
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

pub fn find_open(shell: &Shell, cx: &mut VisualTestContext) -> bool {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| editor.find_status().is_some())
}

/// O topo do texto `needle` na nota ativa.
pub fn top_of(shell: &Shell, cx: &mut VisualTestContext, needle: &str) -> f32 {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let bounds = editor.read_with(cx, |editor, _| {
        editor.bounds_for_offset(editor.text().find(needle).unwrap())
    });
    f32::from(bounds.expect("trecho desenhado").origin.y)
}
