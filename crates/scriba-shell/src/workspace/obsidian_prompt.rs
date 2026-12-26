//! A4: arquivo sob uma pasta com `.obsidian/` que não é vault conhecido. A
//! pergunta é feita uma vez por pasta e a resposta é lembrada. `.obsidian/`
//! nunca é lida nem alterada.

use std::path::{Path, PathBuf};

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::*;

use super::Workspace;
use super::panels::VaultMode;
use super::tabs::Then;
use crate::app;
use crate::i18n::{t, tf};
use crate::views::header::labeled;
use scriba_core::vault::VaultPath;

/// Se o usuário já escolheu abrir esta pasta só como nota.
pub(super) fn standalone_remembered(root: &Path, cx: &App) -> bool {
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_owned());
    app::settings(cx)
        .standalone_folders
        .iter()
        .any(|folder| std::fs::canonicalize(folder).is_ok_and(|folder| folder == root))
}

impl Workspace {
    /// Pergunta se abre o vault inteiro ou só a nota; Esc não grava nada.
    pub fn ask_obsidian(
        &mut self,
        path: PathBuf,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        let body = tf(
            "obsidian.body",
            &[("note", &name), ("folder", &root.display().to_string())],
        );
        let workspace = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, cx| {
            let (workspace, path, root) = (workspace.clone(), path.clone(), root.clone());
            let only_note = {
                let (workspace, path, root) = (workspace.clone(), path.clone(), root.clone());
                move |window: &mut Window, cx: &mut App| {
                    let (path, root) = (path.clone(), root.clone());
                    workspace
                        .update(cx, |this, cx| this.choose_only_note(path, root, window, cx))
                        .ok();
                }
            };
            let whole_vault = move |window: &mut Window, cx: &mut App| {
                let (path, root) = (path.clone(), root.clone());
                workspace
                    .update(cx, |this, cx| {
                        this.choose_whole_vault(path, root, window, cx)
                    })
                    .ok();
            };
            dialog
                .title(t("obsidian.title"))
                .w(px(520.))
                .content({
                    let body = body.clone();
                    move |content, _, _| content.child(body.clone()).child(t("obsidian.warn"))
                })
                .footer(
                    DialogFooter::new()
                        .child(div().debug_selector(|| "obsidian-note".to_owned()).child(
                            labeled(Button::new("obsidian-note"), t("obsidian.note"), cx).on_click(
                                move |_, window, cx| {
                                    window.close_dialog(cx);
                                    only_note(window, cx);
                                },
                            ),
                        ))
                        .child(
                            div().debug_selector(|| "obsidian-vault".to_owned()).child(
                                labeled(
                                    Button::new("obsidian-vault").primary(),
                                    t("obsidian.vault"),
                                    cx,
                                )
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    whole_vault(window, cx);
                                }),
                            ),
                        ),
                )
        });
    }

    /// "Só esta nota": lembra a pasta e abre no modo restrito.
    fn choose_only_note(
        &mut self,
        path: PathBuf,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return;
        };
        let note = VaultPath::new(&name.to_string_lossy())
            .ok()
            .filter(VaultPath::is_note);
        let then: Then = Box::new(move |this, window, cx| {
            if !standalone_remembered(&root, cx) {
                app::update_settings(cx, |settings| settings.standalone_folders.push(root));
            }
            if let Some(note) = note {
                this.open_note(&note, false, window, cx);
            }
        });
        self.switch_vault_then(
            parent.to_owned(),
            VaultMode::Standalone,
            Some(then),
            window,
            cx,
        );
    }

    /// "Abrir o vault inteiro": a pasta vira vault (e entra nos recentes) e a
    /// nota abre nele.
    fn choose_whole_vault(
        &mut self,
        path: PathBuf,
        root: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let then: Then = Box::new(move |this, window, cx| {
            this.open_inside(&path, window, cx);
        });
        self.switch_vault_then(root, VaultMode::Normal, Some(then), window, cx);
    }
}
