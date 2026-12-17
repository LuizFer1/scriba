//! O diálogo "Exportar para HTML": as duas escolhas, o destino e o aviso.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use crate::app;
use crate::i18n::t;
use crate::views::notice;

/// Uma caixa de seleção do diálogo, com o identificador e o rótulo.
fn option(id: &'static str, label: &str, chosen: &Rc<Cell<bool>>) -> impl IntoElement {
    let chosen = chosen.clone();
    div().debug_selector(move || id.to_owned()).child(
        Checkbox::new(id)
            .label(t(label))
            .checked(chosen.get())
            .on_click(move |checked: &bool, window, _| {
                chosen.set(*checked);
                window.refresh();
            }),
    )
}

impl Workspace {
    /// Abre o diálogo para a nota em foco, com as escolhas lembradas.
    pub fn open_export_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.active_path() else {
            return;
        };
        let settings = &app::settings(cx).export;
        let frontmatter = Rc::new(Cell::new(settings.include_frontmatter));
        let title = Rc::new(Cell::new(settings.title));
        let workspace = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let (frontmatter, title) = (frontmatter.clone(), title.clone());
            let fields = (frontmatter.clone(), title.clone());
            let (workspace, note) = (workspace.clone(), note.clone());
            let confirm = move |window: &mut Window, cx: &mut App| {
                app::update_settings(cx, |settings| {
                    settings.export.include_frontmatter = frontmatter.get();
                    settings.export.title = title.get();
                });
                workspace
                    .update(cx, |this, cx| this.choose_export_path(&note, window, cx))
                    .ok();
                true
            };
            let ok = Rc::new(confirm);
            let on_ok = ok.clone();
            dialog
                .title(t("export.title"))
                .w(px(420.))
                .content(move |content, _, _| {
                    content
                        .child(option(
                            "export-frontmatter",
                            "export.frontmatter",
                            &fields.0,
                        ))
                        .child(option("export-title", "export.page_title", &fields.1))
                })
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("export-cancel")
                                .label(t("dialog.cancel"))
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            div().debug_selector(|| "export-ok".to_owned()).child(
                                Button::new("export-ok")
                                    .primary()
                                    .label(t("export.confirm"))
                                    .on_click(move |_, window, cx| {
                                        if ok(window, cx) {
                                            window.close_dialog(cx);
                                        }
                                    }),
                            ),
                        ),
                )
                .on_ok(move |_, window, cx| on_ok(window, cx))
        });
    }

    /// Pergunta onde gravar, na pasta da nota, e exporta para lá.
    fn choose_export_path(
        &mut self,
        note: &VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(fs) = self.fs(cx) else {
            return;
        };
        let folder: PathBuf = note
            .parent()
            .and_then(|parent| fs.vault().absolute_path(&parent).ok())
            .unwrap_or_else(|| fs.root().to_owned());
        let name = format!("{}.html", note.stem());
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        let note = note.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(dest))) = chosen.await else {
                return;
            };
            cx.update(|window, cx| {
                let result = this.read_with(cx, |this, cx| this.export_html_to(&note, &dest, cx));
                match result {
                    Ok(Ok(())) => notice(window, cx, "export.done"),
                    _ => notice(window, cx, "export.failed"),
                }
            })
            .ok();
        })
        .detach();
    }
}
