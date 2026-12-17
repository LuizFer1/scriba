//! A confirmação de uma nota que um link pede para criar.

use std::path::Path;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use crate::i18n::t;

/// O que a confirmação de um pedido de link mostra, só para leitura.
pub(super) struct Confirm {
    pub title: &'static str,
    pub warning: &'static str,
    pub rows: Vec<(&'static str, String)>,
    pub body: String,
    pub ok: &'static str,
}

impl Workspace {
    /// Confirma a criação de uma nota: vault, caminho e conteúdo inteiro.
    pub(super) fn confirm_new_note(
        &mut self,
        vault: &Path,
        note: VaultPath,
        content: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let confirm = Confirm {
            title: "external.new_title",
            warning: "external.new_warning",
            rows: vec![
                ("external.new_vault", vault.display().to_string()),
                ("external.new_path", note.as_str().to_owned()),
            ],
            body: content.clone(),
            ok: "external.new_confirm",
        };
        self.confirm_external(
            confirm,
            move |this, window, cx| this.create_confirmed(&note, &content, window, cx),
            window,
            cx,
        );
    }

    /// Mostra o pedido e só cumpre `accept` se o usuário aceitar. Não há
    /// "não perguntar de novo": cada link pergunta.
    pub(super) fn confirm_external(
        &mut self,
        confirm: Confirm,
        accept: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + Clone + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let workspace = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let (rows, text) = (confirm.rows.clone(), confirm.body.clone());
            let (workspace, accept) = (workspace.clone(), accept.clone());
            let accept = move |window: &mut Window, cx: &mut App| {
                let accept = accept.clone();
                workspace
                    .update(cx, |this, cx| accept(this, window, cx))
                    .ok();
            };
            let on_ok = accept.clone();
            dialog
                .title(t(confirm.title))
                .w(px(520.))
                .content(move |content, _, _| {
                    let content = content.child(t(confirm.warning));
                    let content = rows.iter().fold(content, |content, (label, value)| {
                        content.child(row(label, value))
                    });
                    content.child(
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
                                    .label(t(confirm.ok))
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
