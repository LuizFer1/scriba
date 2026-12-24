//! O diálogo "Exportar para HTML": as duas escolhas, o destino e o aviso.

use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::Sizable as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::export::notice_error;
use crate::app;
use crate::i18n::t;
use crate::settings::PaperChoice;
use crate::ui::notice::notice;

/// O formato que o diálogo exporta; o PDF acrescenta papel, margem e páginas.
#[derive(Clone, Copy, PartialEq)]
pub enum ExportFormat {
    Html,
    Pdf,
}

/// As escolhas do diálogo, lidas ao confirmar.
#[derive(Clone)]
struct Choices {
    frontmatter: Rc<Cell<bool>>,
    title: Rc<Cell<bool>>,
    page_numbers: Rc<Cell<bool>>,
    paper: Rc<Cell<PaperChoice>>,
    margin: Entity<InputState>,
}

/// Os dois papéis, lado a lado; o escolhido fica em destaque.
fn paper_row(paper: &Rc<Cell<PaperChoice>>) -> impl IntoElement {
    let pick = |id: &'static str, label: &'static str, value: PaperChoice| {
        let paper = paper.clone();
        let button = Button::new(id).label(label).small();
        let button = if paper.get() == value {
            button.primary()
        } else {
            button
        };
        div()
            .debug_selector(move || id.to_owned())
            .child(button.on_click(move |_, window, _| {
                paper.set(value);
                window.refresh();
            }))
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(t("export.paper"))
        .child(pick("export-a4", "A4", PaperChoice::A4))
        .child(pick("export-letter", "Letter", PaperChoice::Letter))
}

fn margin_row(margin: &Entity<InputState>) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap_2()
        .child(t("export.margin"))
        .child(
            div()
                .debug_selector(|| "export-margin".to_owned())
                .w(px(80.))
                .child(Input::new(margin).small()),
        )
}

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
    pub fn open_export_dialog(
        &mut self,
        format: ExportFormat,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(note) = self.active_path() else {
            return;
        };
        let settings = &app::settings(cx).export;
        let margin = settings.margin_mm.to_string();
        let choices = Choices {
            frontmatter: Rc::new(Cell::new(settings.include_frontmatter)),
            title: Rc::new(Cell::new(settings.title)),
            page_numbers: Rc::new(Cell::new(settings.page_numbers)),
            paper: Rc::new(Cell::new(settings.paper)),
            margin: cx.new(|cx| InputState::new(window, cx).default_value(margin)),
        };
        let workspace = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let fields = choices.clone();
            let (workspace, note, choices) = (workspace.clone(), note.clone(), choices.clone());
            let confirm = move |window: &mut Window, cx: &mut App| {
                remember(&choices, format, cx);
                workspace
                    .update(cx, |this, cx| this.start_export(format, &note, window, cx))
                    .ok();
                true
            };
            let ok = Rc::new(confirm);
            let on_ok = ok.clone();
            dialog
                .title(t(match format {
                    ExportFormat::Html => "export.title",
                    ExportFormat::Pdf => "export.title_pdf",
                }))
                .w(px(420.))
                .content(move |content, _, _| {
                    let content = content
                        .child(option(
                            "export-frontmatter",
                            "export.frontmatter",
                            &fields.frontmatter,
                        ))
                        .child(option("export-title", "export.page_title", &fields.title));
                    if format == ExportFormat::Html {
                        return content;
                    }
                    content
                        .child(paper_row(&fields.paper))
                        .child(margin_row(&fields.margin))
                        .child(option(
                            "export-page-numbers",
                            "export.page_numbers",
                            &fields.page_numbers,
                        ))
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

    /// Pergunta onde gravar, na pasta da nota, e exporta para lá. O PDF sem
    /// navegador avisa antes de perguntar.
    fn start_export(
        &mut self,
        format: ExportFormat,
        note: &VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let browser = (format == ExportFormat::Pdf)
            .then(|| super::export::pdf_browser(cx))
            .flatten();
        if format == ExportFormat::Pdf && browser.is_none() {
            return notice_error(window, cx, &t("export.pdf_no_browser"));
        }
        let Some(fs) = self.fs(cx) else {
            return;
        };
        let folder: PathBuf = note
            .parent()
            .and_then(|parent| fs.vault().absolute_path(&parent).ok())
            .unwrap_or_else(|| fs.root().to_owned());
        let extension = if format == ExportFormat::Pdf {
            "pdf"
        } else {
            "html"
        };
        let name = format!("{}.{extension}", note.stem());
        let chosen = cx.prompt_for_new_path(&folder, Some(&name));
        let note = note.clone();
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(dest))) = chosen.await else {
                return;
            };
            match browser {
                None => {
                    cx.update(|window, cx| {
                        let result =
                            this.read_with(cx, |this, cx| this.export_html_to(&note, &dest, cx));
                        match result {
                            Ok(Ok(())) => notice(window, cx, "export.done"),
                            _ => notice(window, cx, "export.failed"),
                        }
                    })
                    .ok();
                }
                Some(browser) => super::export::export_pdf(this, &note, &dest, browser, cx).await,
            }
        })
        .detach();
    }
}

/// Guarda as escolhas nas configurações; a margem inválida mantém a anterior.
fn remember(choices: &Choices, format: ExportFormat, cx: &mut App) {
    let margin = choices.margin.read(cx).value().trim().parse::<u32>().ok();
    app::update_settings(cx, |settings| {
        settings.export.include_frontmatter = choices.frontmatter.get();
        settings.export.title = choices.title.get();
        if format == ExportFormat::Pdf {
            settings.export.page_numbers = choices.page_numbers.get();
            settings.export.paper = choices.paper.get();
            settings.export.margin_mm = margin.unwrap_or(settings.export.margin_mm);
        }
    });
}
