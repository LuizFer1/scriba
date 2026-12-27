//! Desfazer as mudanças de uma nota: volta ao último commit sem perder o que há
//! agora. O texto é trocado por uma edição, que o Ctrl+Z desfaz; o que não tem
//! como voltar assim vai antes para a lixeira.

use std::path::{Path, PathBuf};

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::component::dialog::DialogButtonProps;
use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_shell::i18n::{t, tf};
use scriba_shell::theme::metrics::RADIUS_XL;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::fs::{FsError, VaultFs};

use crate::diff::text;
use crate::diff_view::name_of;
use crate::{ChangeKind, Repository, shared};

#[derive(Clone, PartialEq)]
enum Undo {
    /// O commit não a tem.
    Trash,
    /// Foi apagada.
    Restore(Vec<u8>),
    Rewrite(String),
    /// Não é texto: a de agora vai para a lixeira, e a do commit entra.
    Replace(Vec<u8>),
}

impl Undo {
    fn question(&self) -> SharedString {
        t(match self {
            Self::Trash => "git.undo.new",
            Self::Restore(_) => "git.undo.deleted",
            Self::Rewrite(_) => "git.undo.edited",
            Self::Replace(_) => "git.undo.binary",
        })
    }
}

/// Uma renomeada tem o texto noutro caminho: desfazer aqui a perderia.
pub(crate) fn offered(kind: &ChangeKind) -> bool {
    !matches!(kind, ChangeKind::Renamed { .. })
}

fn renamed(path: &VaultPath, cx: &mut App) -> bool {
    let service = shared(cx);
    let Repository::Ready(status) = service.read(cx).repository() else {
        return false;
    };
    let mut changes = status.changes.iter();
    changes.any(|change| change.path == *path && !offered(&change.kind))
}

/// Lê a nota no último commit e pergunta, dizendo o que vai acontecer.
pub(crate) fn ask(
    path: VaultPath,
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    if !renamed(&path, cx) {
        review(path, None, workspace, window, cx);
    }
}

/// Lê o commit e o disco. Desfaz se ainda é o que a pessoa aceitou em `agreed`;
/// senão pergunta: uma sincronização pode ter passado com a pergunta aberta.
fn review(
    path: VaultPath,
    agreed: Option<(PathBuf, Undo)>,
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    // Com a junção em curso, o arquivo é dela.
    let Some((vault, find)) = shared(cx).update(cx, |service, cx| service.ready(cx)) else {
        return workspace.toast_error(t("git.undo.failed"), window, cx);
    };
    // A nota com o que ainda não foi gravado: o que não é texto não se lê.
    let is_text = workspace.read_note(&path, cx).is_ok();
    let (root, read_path) = (vault.clone(), path.clone());
    let read = cx.background_spawn(async move {
        let git = find(&root)?.git;
        git.check_idle()?;
        git.committed(&read_path)
    });
    cx.spawn_in(window, async move |this, cx| {
        let committed = read.await;
        let _ = this.update_in(cx, |this, window, cx| {
            let Some(fs) = open_vault(this, &vault, cx) else {
                return;
            };
            let there = on_disk(&fs, &path);
            // Seguir um link escreveria na nota para onde ele aponta.
            let link = there.as_ref().is_some_and(|full| full.is_symlink());
            let Some(committed) = committed.ok().filter(|_| !link) else {
                return this.toast_error(t("git.undo.failed"), window, cx);
            };
            let Some(undo) = plan(committed, there.is_some(), is_text) else {
                return;
            };
            let agreed = agreed.is_some_and(|(root, agreed)| root == vault && agreed == undo);
            if !agreed {
                return confirm(vault, path, undo, window, cx);
            }
            if shared(cx).read(cx).is_syncing()
                || apply(this, &fs, &path, undo, window, cx).is_err()
            {
                this.toast_error(t("git.undo.failed"), window, cx);
            }
        });
    })
    .detach();
}

fn plan(committed: Option<Vec<u8>>, there: bool, is_text: bool) -> Option<Undo> {
    Some(match committed {
        None if there => Undo::Trash,
        None => return None,
        Some(bytes) if !there => Undo::Restore(bytes),
        Some(bytes) => match text(&bytes).filter(|_| is_text) {
            Some(text) => Undo::Rewrite(text.to_owned()),
            None => Undo::Replace(bytes),
        },
    })
}

/// O vault, se ainda é o que está aberto.
fn open_vault(workspace: &Workspace, vault: &Path, cx: &App) -> Option<VaultFs> {
    workspace.fs(cx).filter(|fs| fs.root() == vault)
}

/// O caminho no disco, se há um arquivo lá.
fn on_disk(fs: &VaultFs, path: &VaultPath) -> Option<PathBuf> {
    let full = fs.absolute(path).ok()?;
    full.symlink_metadata().is_ok().then_some(full)
}

fn confirm(
    vault: PathBuf,
    path: VaultPath,
    undo: Undo,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let title = tf("git.undo.title", &[("name", name_of(&path))]);
    let workspace = cx.weak_entity();
    window.open_alert_dialog(cx, move |dialog, _, _| {
        let (workspace, vault) = (workspace.clone(), vault.clone());
        let (path, undo) = (path.clone(), undo.clone());
        dialog
            .rounded(px(RADIUS_XL))
            .title(title.clone())
            .description(undo.question())
            .button_props(
                DialogButtonProps::default()
                    .ok_text(t("git.undo.confirm"))
                    .ok_variant(ButtonVariant::Danger)
                    .cancel_text(t("dialog.cancel"))
                    .cancel_variant(ButtonVariant::Ghost)
                    .show_cancel(true),
            )
            .on_ok(move |_, window, cx| {
                let agreed = Some((vault.clone(), undo.clone()));
                // O desfazer corre depois que o diálogo fechar e devolver o foco:
                // assim ele fica na nota, onde o Ctrl+Z é esperado.
                workspace
                    .update(cx, |this, cx| {
                        review(path.clone(), agreed, this, window, cx)
                    })
                    .ok();
                true
            })
    });
}

fn apply(
    workspace: &mut Workspace,
    fs: &VaultFs,
    path: &VaultPath,
    undo: Undo,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), FsError> {
    let bytes = match undo {
        Undo::Trash => {
            workspace.delete(path, window, cx);
            return Ok(());
        }
        Undo::Rewrite(text) => {
            // Só numa aba o Ctrl+Z alcança a mudança.
            workspace.go_to_note(path, false, window, cx);
            if workspace.active_path().as_ref() != Some(path) {
                return Err(FsError::NotFound);
            }
            // O editor guarda o BOM à parte.
            let typed = text.trim_start_matches('\u{feff}').to_owned();
            workspace.edit_note(path, |_| typed, window, cx)?;
            return restore_framing(workspace, fs, path, text.as_bytes(), window, cx);
        }
        Undo::Restore(bytes) => bytes,
        Undo::Replace(bytes) => {
            fs.trash(path)?;
            bytes
        }
    };
    fs.create_file(path, &bytes)?;
    let full = fs.absolute(path)?;
    workspace.external_changed(vec![full], window, cx);
    Ok(())
}

/// A gravação mantém o fim de linha e o BOM do arquivo que estava no disco: se
/// só eles diferem do commit, grava os bytes dele.
fn restore_framing(
    workspace: &mut Workspace,
    fs: &VaultFs,
    path: &VaultPath,
    committed: &[u8],
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), FsError> {
    let unframed = |bytes: &[u8]| {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let kept = bytes.iter().copied().filter(|byte| *byte != b'\r');
        kept.collect::<Vec<_>>()
    };
    let full = fs.absolute(path)?;
    let disk = std::fs::read(&full).map_err(|_| FsError::Io)?;
    if disk != committed && unframed(&disk) == unframed(committed) {
        std::fs::write(&full, committed).map_err(|_| FsError::Io)?;
        workspace.external_changed(vec![full], window, cx);
    }
    Ok(())
}
