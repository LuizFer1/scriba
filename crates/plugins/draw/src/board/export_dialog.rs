//! O diálogo "Exportar desenho" (canvas `Quadro-estados`): as escolhas, a
//! prévia, Copiar como PNG e Salvar.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, StyledExt as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::theme::metrics::*;
use scriba_shell::ui::notice::notice;
use scriba_shell::views::header::labeled;
use scriba_shell::workspace::chrome::{segmented_sized, switch};
use scriba_shell::workspace::file_kinds::file_kinds;

use super::Board;
use super::gestures::stamp;
use crate::export::{Format, Options, export, svg};
use crate::files::{self, Contents, Files};
use crate::paint::{Theme, fits, parse, render};
use crate::scene::Scene;

/// A caixa da prévia, por dentro.
const PREVIEW: [f32; 2] = [DRAW_EXPORT_WIDTH - 72., DRAW_EXPORT_PREVIEW];
const FORMATS: [(&str, Format); 3] = [
    ("draw-export-png", Format::Png),
    ("draw-export-svg", Format::Svg),
    ("draw-export-excalidraw", Format::Excalidraw),
];

/// A prévia pintada, o tamanho dela na caixa e o do desenho.
type Preview = (Arc<RenderImage>, [f32; 2], [f64; 2]);

/// Põe o desenho na área de transferência como PNG. As imagens de `found`
/// ainda são lidas; sem isso, `job` já as tem.
fn copy_png(mut job: Job, found: Option<Files>, window: &mut Window, cx: &mut App) {
    job.format = Format::Png;
    window
        .spawn(cx, async move |cx| {
            let png = cx.background_executor().spawn(async move {
                if let Some(found) = found {
                    job.contents = Arc::new(files::contents(&found));
                }
                job.bytes()
            });
            let png = png.await;
            cx.update(|window, cx| {
                let copied = png.is_some();
                if let Some(png) = png {
                    let image = Image::from_bytes(ImageFormat::Png, png);
                    cx.write_to_clipboard(ClipboardItem::new_image(&image));
                }
                let message = if copied {
                    "draw.export.copied"
                } else {
                    "draw.export.failed"
                };
                notice(window, cx, message);
            })
            .ok();
        })
        .detach();
}

/// O que exportar, sem depender do diálogo continuar aberto.
#[derive(Clone)]
struct Job {
    scene: Arc<Scene>,
    contents: Arc<Contents>,
    format: Format,
    options: Options,
}

impl Job {
    fn bytes(&self) -> Option<Vec<u8>> {
        let load = files::cached(&self.contents);
        export(
            &self.scene,
            self.format,
            &self.options,
            &load,
            stamp().updated,
        )
    }

    /// A prévia, do tamanho da caixa. O `.excalidraw` é mostrado como o quadro.
    fn preview(&self, density: f32) -> Option<Preview> {
        let load = files::cached(&self.contents);
        let tree = parse(&svg(&self.scene, &self.options, &load)?)?;
        let size = tree.size();
        let fit = (PREVIEW[0] / size.width())
            .min(PREVIEW[1] / size.height())
            .min(1.);
        let pixels = render(&tree, f64::from(fit * density), None)?;
        let shown = [size.width() * fit, size.height() * fit];
        let full = [size.width().into(), size.height().into()];
        Some((files::resizable_image(pixels)?, shown, full))
    }
}

struct ExportDialog {
    job: Job,
    /// Os escolhidos no quadro quando o diálogo abriu.
    selected: HashSet<String>,
    folder: PathBuf,
    name: String,
    /// O nome do arquivo aberto, que a sugestão não repete.
    own: String,
    /// As imagens do vault já foram lidas: antes disso não há o que exportar.
    ready: bool,
    preview: Option<Preview>,
    painting: Option<Task<()>>,
}

impl ExportDialog {
    fn repaint(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let job = self.job.clone();
        let density = window.scale_factor();
        self.painting = Some(cx.spawn(async move |this, cx| {
            let painted = cx
                .background_executor()
                .spawn(async move { job.preview(density) })
                .await;
            this.update(cx, |this, cx| {
                this.drop_preview(cx);
                this.preview = painted;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }

    fn drop_preview(&mut self, cx: &mut App) {
        if let Some((image, ..)) = self.preview.take() {
            cx.drop_image(image, None);
        }
    }

    /// As imagens já foram lidas e há algum elemento vivo.
    fn has_drawing(&self) -> bool {
        self.ready && self.job.scene.elements.iter().any(|one| !one.is_deleted)
    }

    /// Se o PNG sai na escala escolhida.
    fn png_fits(&self) -> bool {
        let scale = f64::from(self.job.options.scale);
        let full = self.preview.as_ref().map(|(.., full)| *full);
        full.is_none_or(|[width, height]| fits(width, height, scale))
    }

    fn can_save(&self) -> bool {
        self.has_drawing() && (self.job.format != Format::Png || self.png_fits())
    }

    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let job = self.job.clone();
        window.close_dialog(cx);
        copy_png(job, None, window, cx);
    }

    /// Pergunta onde gravar, na pasta do desenho; por cima de um arquivo, quem
    /// pergunta é o sistema.
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let job = self.job.clone();
        let mut name = format!("{}.{}", self.name, job.format.extension());
        if name == self.own {
            name = format!("{} 2.{}", self.name, job.format.extension());
        }
        let chosen = cx.prompt_for_new_path(&self.folder, Some(&name));
        window.close_dialog(cx);
        window
            .spawn(cx, async move |cx| {
                let Ok(Ok(Some(dest))) = chosen.await else {
                    return;
                };
                let written = cx.background_executor().spawn(async move {
                    let bytes = job.bytes()?;
                    scriba_core::atomic::write_atomic(&dest, &bytes).ok()
                });
                let written = written.await.is_some();
                cx.update(|window, cx| {
                    let message = if written {
                        "draw.export.done"
                    } else {
                        "draw.export.failed"
                    };
                    notice(window, cx, message);
                })
                .ok();
            })
            .detach();
    }

    fn row(label: &str, control: impl IntoElement, cx: &App) -> Div {
        div()
            .h_flex()
            .h(zoomed(cx, DRAW_EXPORT_ROW))
            .child(
                div()
                    .flex_1()
                    .text_color(cx.theme().secondary_foreground)
                    .child(t(label)),
            )
            .child(control)
    }

    /// Uma linha de segmentos; `pick` muda o trabalho pelo índice clicado.
    fn choices(
        &self,
        id: &'static str,
        items: Vec<(&'static str, SharedString)>,
        selected: usize,
        pick: fn(&mut Job, usize),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let items = items
            .into_iter()
            .map(|(name, label)| (name.to_owned(), label))
            .collect();
        let dialog = cx.entity();
        let on_select = move |ix: usize, window: &mut Window, cx: &mut App| {
            dialog.update(cx, |this, cx| {
                pick(&mut this.job, ix);
                this.repaint(window, cx);
            });
        };
        let size = (DIALOG_SEGMENT - 4., TEXT_SMALL);
        segmented_sized(id, items, Some(selected), on_select, size, cx)
    }

    /// Uma linha com interruptor, clicável inteira.
    fn toggle(
        id: &'static str,
        label: &str,
        on: bool,
        run: fn(&mut Self),
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        Self::row(label, switch(on, cx), cx)
            .id(id)
            .debug_selector(move || id.to_owned())
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                run(this);
                this.repaint(window, cx);
            }))
    }

    fn format_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let items = FORMATS.iter().map(|&(name, format)| {
            let label = match format {
                Format::Png => "PNG",
                Format::Svg => "SVG",
                Format::Excalidraw => ".excalidraw",
            };
            (name, SharedString::from(label))
        });
        let chosen = FORMATS.iter().position(|(_, one)| *one == self.job.format);
        let formats = self.choices(
            "draw-export-format",
            items.collect(),
            chosen.unwrap_or_default(),
            |job, ix| job.format = FORMATS.get(ix).map_or(Format::Png, |one| one.1),
            cx,
        );
        Self::row("draw.export.format", formats, cx).into_any_element()
    }

    fn scale_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let items = vec![
            ("draw-export-1x", "1x".into()),
            ("draw-export-2x", "2x".into()),
            ("draw-export-3x", "3x".into()),
        ];
        let chosen = usize::from(self.job.options.scale.saturating_sub(1));
        let pick = |job: &mut Job, ix: usize| job.options.scale = ix as u8 + 1;
        let scales = self.choices("draw-export-scale", items, chosen, pick, cx);
        Self::row("draw.style.size", scales, cx).into_any_element()
    }

    fn theme_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let items = vec![
            ("draw-export-light", t("draw.export.light")),
            ("draw-export-dark", t("draw.export.dark")),
        ];
        let chosen = usize::from(self.job.options.theme == Theme::Dark);
        let pick = |job: &mut Job, ix: usize| {
            job.options.theme = if ix == 0 { Theme::Light } else { Theme::Dark };
        };
        let themes = self.choices("draw-export-theme", items, chosen, pick, cx);
        Self::row("draw.export.theme", themes, cx).into_any_element()
    }

    /// Sem nada escolhido no quadro, fica apagado e não liga.
    fn only_row(&self, cx: &mut Context<Self>) -> AnyElement {
        let only = Self::toggle(
            "draw-export-only",
            "draw.export.only_selected",
            self.job.options.only.is_some(),
            |this| {
                let turn_on = this.job.options.only.is_none() && !this.selected.is_empty();
                this.job.options.only = turn_on.then(|| this.selected.clone());
            },
            cx,
        );
        div()
            .when(self.selected.is_empty(), |this| this.opacity(0.5))
            .child(only)
            .into_any_element()
    }

    fn background_row(&self, cx: &mut Context<Self>) -> AnyElement {
        Self::toggle(
            "draw-export-background",
            "draw.export.background",
            self.job.options.background,
            |this| this.job.options.background = !this.job.options.background,
            cx,
        )
        .into_any_element()
    }

    /// Cada formato mostra só as escolhas que valem para ele.
    fn rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let format = self.job.format;
        let mut rows = vec![self.format_row(cx)];
        if format == Format::Png {
            rows.push(self.scale_row(cx));
        }
        if format != Format::Excalidraw {
            rows.push(self.theme_row(cx));
        }
        rows.push(self.only_row(cx));
        if format != Format::Excalidraw {
            rows.push(self.background_row(cx));
        }
        rows
    }

    fn buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let cancel = Button::new("draw-export-cancel").ghost();
        let cancel = labeled(cancel, t("dialog.cancel"), cx)
            .on_click(|_, window, cx| window.close_dialog(cx));
        let copy = labeled(Button::new("draw-export-copy"), t("draw.export.copy"), cx)
            .disabled(!(self.has_drawing() && self.png_fits()))
            .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx)));
        let save = Button::new("draw-export-save").primary();
        let save = labeled(save, t("draw.export.save"), cx)
            .disabled(!self.can_save())
            .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)));
        div()
            .h_flex()
            .justify_end()
            .gap(px(SPACE_2))
            .mt(px(SPACE_4))
            .child(cancel)
            .child(
                div()
                    .debug_selector(|| "draw-export-copy".to_owned())
                    .child(copy),
            )
            .child(
                div()
                    .debug_selector(|| "draw-export-save".to_owned())
                    .child(save),
            )
    }
}

impl Render for ExportDialog {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let too_large = (!self.png_fits()).then(|| {
            div()
                .debug_selector(|| "draw-export-too-large".to_owned())
                .text_color(cx.theme().warning)
                .child(t("draw.export.too_large"))
        });
        let preview = self.preview.clone().map(|(image, [width, height], _)| {
            div()
                .debug_selector(|| "draw-export-preview".to_owned())
                .child(img(ImageSource::Render(image)).w(px(width)).h(px(height)))
        });
        let rows = self.rows(cx);
        let buttons = self.buttons(cx);
        div()
            .v_flex()
            .text_size(zoomed(cx, TEXT_BODY))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .h(px(DRAW_EXPORT_PREVIEW + 28.))
                    .mb(px(SPACE_2P5))
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .children(preview),
            )
            .children(rows)
            .children(too_large)
            .child(buttons)
    }
}

impl Board {
    /// A pasta do desenho e o nome dele sem o final, para sugerir o arquivo.
    fn export_place(&self, cx: &mut App) -> Option<(PathBuf, String, String)> {
        let note = self.note.clone();
        let workspace = self.context.workspace.clone();
        let path = workspace
            .update(cx, |workspace, _| workspace.path_of(&note))
            .ok()??;
        let fs = self.context.vault.read(cx).fs.as_ref()?;
        let folder = path
            .parent()
            .and_then(|parent| fs.vault().absolute_path(&parent).ok())
            .unwrap_or_else(|| fs.root().to_owned());
        let name = file_kinds(cx).display_name(&path).to_owned();
        Some((folder, name, path.name().to_owned()))
    }

    /// O desenho como o texto o diz agora, no tema em uso, e onde estão as
    /// imagens dele, ainda por ler.
    fn export_job(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<(Job, Files)> {
        // O que está por escrever entra no que é exportado.
        self.commit_text(window, cx);
        self.save(window, cx);
        let scene = Scene::read(&self.note.read(cx).text(cx)).ok()?;
        let found = files::locate(&files::names(&scene), &self.context, cx);
        let job = Job {
            scene: Arc::new(scene),
            contents: Arc::default(),
            format: Format::Png,
            options: Options {
                only: None,
                background: true,
                theme: files::theme(cx),
                scale: 2,
            },
        };
        Some((job, found))
    }

    /// "Copiar como PNG" do menu do elemento: só o que está escolhido.
    pub(crate) fn copy_selection(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(sheet)) = &self.sheet else {
            return;
        };
        let selected = sheet.editor.selected_ids();
        if selected.is_empty() {
            return;
        }
        if let Some((mut job, found)) = self.export_job(window, cx) {
            job.options.only = Some(selected);
            copy_png(job, Some(found), window, cx);
        }
    }

    /// Abre o diálogo sobre o desenho.
    pub(crate) fn open_export(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((job, found)) = self.export_job(window, cx) else {
            return;
        };
        let selected = match &self.sheet {
            Some(Ok(sheet)) => sheet.editor.selected_ids(),
            _ => HashSet::new(),
        };
        let Some((folder, name, own)) = self.export_place(cx) else {
            return;
        };
        let dialog = cx.new(|cx| {
            cx.on_release(ExportDialog::drop_preview).detach();
            ExportDialog {
                job,
                selected,
                folder,
                name,
                own,
                ready: false,
                preview: None,
                painting: None,
            }
        });
        // As imagens são lidas fora da thread da interface.
        dialog.update(cx, |_, cx| {
            cx.spawn_in(window, async move |this, cx| {
                let read = cx
                    .background_executor()
                    .spawn(async move { files::contents(&found) });
                let contents = Arc::new(read.await);
                this.update_in(cx, |this, window, cx| {
                    this.job.contents = contents;
                    this.ready = true;
                    this.repaint(window, cx);
                })
                .ok();
            })
            .detach();
        });
        window.open_dialog(cx, move |shown, _, _| {
            let dialog = dialog.clone();
            let on_enter = dialog.clone();
            shown
                .title(t("draw.export.title"))
                .w(px(DRAW_EXPORT_WIDTH))
                .content(move |content, _, _| content.child(dialog.clone()))
                // Enter salva; o `save` já fecha o diálogo.
                .on_ok(move |_, window, cx| {
                    on_enter.update(cx, |this, cx| {
                        if this.can_save() {
                            this.save(window, cx);
                        }
                    });
                    false
                })
        });
    }
}
