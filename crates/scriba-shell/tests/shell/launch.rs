//! Abrir o Scriba com um arquivo quando a configuração lembra outro vault.

use super::*;

/// O vault B é o último lembrado; o arquivo pedido pode estar em outro lugar.
fn launch_remembering<'a>(
    cx: &'a mut TestAppContext,
    last: &Path,
    recent: &[&Path],
    file: PathBuf,
) -> (Shell, &'a mut VisualTestContext) {
    let mut settings = pt_br_settings();
    settings.last_vault = Some(last.to_owned());
    settings.recent_vaults = recent.iter().map(|path| path.to_path_buf()).collect();
    launch_with(cx, settings, Request::Open(file))
}

fn opened(shell: &Shell, cx: &mut VisualTestContext) -> Option<(PathBuf, VaultMode)> {
    cx.update(|_, cx| {
        let vault = shell.read(cx).vault().read(cx);
        let root = vault.fs.as_ref()?.root();
        Some((std::fs::canonicalize(root).ok()?, vault.mode))
    })
}

fn canonical(dir: &TempDir) -> PathBuf {
    std::fs::canonicalize(dir.path()).unwrap()
}

#[gpui_kit::test]
fn a_note_of_a_marked_vault_opens_there_not_in_the_last_vault(cx: &mut TestAppContext) {
    let a = vault(&[("pasta/n.md", ""), (".scriba/config.json", "{}")]);
    let b = vault(&[("b.md", "")]);
    let (shell, cx) = launch_remembering(cx, b.path(), &[b.path()], a.path().join("pasta/n.md"));
    assert_eq!(opened(&shell, cx), Some((canonical(&a), VaultMode::Normal)));
    assert_eq!(tabs(&shell, cx), ["pasta/n.md"]);
}

#[gpui_kit::test]
fn a_note_of_a_known_vault_opens_there(cx: &mut TestAppContext) {
    let a = vault(&[("n.md", "")]);
    let b = vault(&[("b.md", "")]);
    let recent = [a.path(), b.path()];
    let (shell, cx) = launch_remembering(cx, b.path(), &recent, a.path().join("n.md"));
    assert_eq!(opened(&shell, cx), Some((canonical(&a), VaultMode::Normal)));
    assert_eq!(tabs(&shell, cx), ["n.md"]);
}

#[gpui_kit::test]
fn a_loose_note_opens_alone_not_in_the_last_vault(cx: &mut TestAppContext) {
    let loose = vault(&[("n.md", "")]);
    let b = vault(&[("b.md", "")]);
    let (shell, cx) = launch_remembering(cx, b.path(), &[b.path()], loose.path().join("n.md"));
    let standalone = (canonical(&loose), VaultMode::Standalone);
    assert_eq!(opened(&shell, cx), Some(standalone));
    assert_eq!(tabs(&shell, cx), ["n.md"]);
}

#[gpui_kit::test]
fn a_missing_note_warns_without_opening_the_last_vault(cx: &mut TestAppContext) {
    let b = vault(&[("b.md", "")]);
    let missing = b.path().join("outra pasta/n.md");
    let (shell, cx) = launch_remembering(cx, b.path(), &[b.path()], missing);
    assert_eq!(opened(&shell, cx), None);
    assert_eq!(cx.update(|window, cx| window.notifications(cx).len()), 1);
}

#[gpui_kit::test]
fn without_a_file_the_last_vault_opens(cx: &mut TestAppContext) {
    let b = vault(&[("b.md", "")]);
    let mut settings = pt_br_settings();
    settings.last_vault = Some(b.path().to_owned());
    let (shell, cx) = launch_with(cx, settings, Request::Activate);
    assert_eq!(opened(&shell, cx), Some((canonical(&b), VaultMode::Normal)));
}
