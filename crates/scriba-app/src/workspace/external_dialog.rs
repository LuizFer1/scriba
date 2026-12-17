//! A confirmação de uma nota que um link pede para criar.

use std::path::Path;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use crate::i18n::t;

impl Workspace {
    /// Mostra o vault, o caminho e o conteúdo inteiro, só para leitura. Não há
    /// "não perguntar de novo": cada link pergunta.
    pub(super) fn confirm_new_note(
        &mut self,
        vault: &Path,
        note: VaultPath,
        content: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let vault = vault.display().to_string();
        let workspace = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let (vault, path, text) = (vault.clone(), note.as_str().to_owned(), content.clone());
            let (workspace, note, content) = (workspace.clone(), note.clone(), content.clone());
            let accept = move |window: &mut Window, cx: &mut App| {
                let (note, content) = (note.clone(), content.clone());
                workspace
                    .update(cx, |this, cx| {
                        this.create_confirmed(&note, &content, window, cx)
                    })
                    .ok();
            };
            let on_ok = accept.clone();
            dialog
                .title(t("external.new_title"))
                .w(px(520.))
                .content(move |content, _, _| {
                    content
                        .child(t("external.new_warning"))
                        .child(row("external.new_vault", &vault))
                        .child(row("external.new_path", &path))
                        .child(
                            div()
                                .id("external-content")
                                .debug_selector(|| "external-content".to_owned())
                                .max_h(px(240.))
                                .overflow_y_scroll()
                                .p_2()
                                .border_1()
                                .rounded_md()
                                .font_family("monospace")
                                .child(text.clone()),
                        )
                })
                .footer(
                    DialogFooter::new()
                        .child(
                            div().debug_selector(|| "external-cancel".to_owned()).child(
                                Button::new("external-cancel")
                                    .label(t("dialog.cancel"))
                                    .on_click(|_, window, cx| window.close_dialog(cx)),
                            ),
                        )
                        .child(
                            div().debug_selector(|| "external-ok".to_owned()).child(
                                Button::new("external-ok")
                                    .primary()
                                    .label(t("external.new_confirm"))
                                    .on_click(move |_, window, cx| {
                                        accept(window, cx);
                                        window.close_dialog(cx);
                                    }),
                            ),
                        ),
                )
                .on_ok(move |_, window, cx| {
                    on_ok(window, cx);
                    true
                })
        });
    }

    /// Só o aceite chega aqui: cria a nota e a abre.
    fn create_confirmed(
        &mut self,
        note: &VaultPath,
        content: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(fs) = self.fs(cx) else {
            return;
        };
        match fs.create_note_at(note, content) {
            Ok(note) => self.open_note(&note, false, window, cx),
            Err(error) => self.report(error, window, cx),
        }
    }
}

fn row(label: &str, value: &str) -> impl IntoElement {
    div()
        .flex()
        .gap_2()
        .child(div().font_weight(FontWeight::SEMIBOLD).child(t(label)))
        .child(value.to_owned())
}
