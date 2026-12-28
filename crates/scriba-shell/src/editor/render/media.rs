//! Imagens e notas incorporadas.

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::links::{EMBED_DEPTH, percent_decode};
use scriba_core::preview::{Image, UnitKind};
use scriba_core::vault::VaultPath;

use super::Row;
use crate::editor::MarkdownEditor;
use crate::editor::resources::Embed;
use crate::svg::image_source;

const EMBED_LIMIT: usize = 100;
/// Separa os identificadores dos elementos de cada embed.
const EMBED_IDS: usize = 1_000_003;

/// Um arquivo embutido que um plugin desenha.
#[derive(Clone, Debug, PartialEq)]
pub struct EmbedFile {
    /// `None` se o arquivo não existe.
    pub path: Option<VaultPath>,
    /// O alvo escrito, já sem `%20`.
    pub target: String,
    /// O texto depois de `|`; vazio se não há.
    pub label: String,
    /// Falso dentro de uma nota embutida.
    pub interactive: bool,
    /// Onde a linha dele acaba no texto da nota, para pôr algo logo abaixo;
    /// `None` se a nota não está em edição.
    pub ends: Option<usize>,
}

pub type EmbedRenderer = Rc<dyn Fn(&EmbedFile, &mut Window, &mut App) -> AnyElement>;

pub(super) fn is_image_path(target: &str) -> bool {
    let target = target.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".bmp"]
        .iter()
        .any(|extension| target.ends_with(extension))
}

impl MarkdownEditor {
    pub(super) fn resolve_image(&self, target: &str) -> Option<PathBuf> {
        if target.contains("://") {
            return None;
        }
        self.resources.image(&percent_decode(target))
    }

    /// Imagens e embeds que ocupam a unidade sozinhos.
    pub(super) fn render_media(
        &mut self,
        row: &Row,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut element = div().w_full().flex().flex_col().gap(px(8.)).py(px(4.));
        for (ix, image) in row.unit.images.iter().enumerate() {
            element = element.child(self.render_image(row, ix, image, window, cx));
        }
        element.into_any_element()
    }

    fn render_image(
        &mut self,
        row: &Row,
        image_ix: usize,
        image: &Image,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let source = &row.source[image.range.clone()];
        let missing = |cx: &App| {
            div()
                .text_color(cx.theme().muted_foreground)
                .child(SharedString::from(source.to_owned()))
                .into_any_element()
        };
        if let Some(element) = self.render_file(row, image, window, cx) {
            // Um id próprio para o que o plugin desenhar aqui dentro.
            // Dentro de embeds `ix` é enorme, como em `base` abaixo.
            let id = row.ix.wrapping_mul(EMBED_LIMIT).wrapping_add(image_ix);
            return div()
                .id(("embed-file", id))
                .w_full()
                .child(element)
                .into_any_element();
        }
        if image.embed && !is_image_path(&image.target) {
            if row.depth >= EMBED_DEPTH {
                return div()
                    .debug_selector(|| "embed-limit".to_owned())
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .text_color(cx.theme().muted_foreground)
                    .child(Icon::new(IconName::Ellipsis))
                    .child(SharedString::from(source.to_owned()))
                    .into_any_element();
            }
            return match self.resources.embed(&image.target) {
                Some(embed) => {
                    // Identificadores próprios para os elementos de dentro.
                    let base = row
                        .ix
                        .wrapping_add(1)
                        .wrapping_mul(EMBED_IDS)
                        .wrapping_add(image_ix * EMBED_LIMIT);
                    self.render_embed(&embed, base, row.depth + 1, window, cx)
                }
                None => missing(cx),
            };
        }
        match self.resolve_image(&image.target) {
            Some(path) => {
                // `![[foto.png|300]]`: o texto alternativo é a largura.
                let width = image.embed.then(|| image.alt.parse::<f32>().ok()).flatten();
                img(image_source(path))
                    .max_w_full()
                    .rounded(px(6.))
                    .when_some(width, |this, width| this.w(px(width)))
                    .into_any_element()
            }
            None => missing(cx),
        }
    }

    /// O arquivo desenhado por um plugin, se a extensão dele foi registrada.
    fn render_file(
        &self,
        row: &Row,
        image: &Image,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        if is_image_path(&image.target) || image.target.contains("://") {
            return None;
        }
        let target = percent_decode(&image.target);
        // O fragmento (`#^frame=…`) não muda o arquivo nem quem o desenha; mas
        // o nome de um anexo pode ter um `#`.
        let cut = target.split('#').next().unwrap_or_default().trim_end();
        let whole = self.resources.embed_renderer(&target);
        let name = if whole.is_some() { &target } else { cut };
        let renderer = whole.or_else(|| self.resources.embed_renderer(cut))?;
        // Sem `|`, o texto alternativo é o próprio alvo.
        let label = Some(&image.alt).filter(|alt| **alt != image.target);
        let line_end = || {
            let rest = &row.source[image.range.end..];
            image.range.end + rest.find(['\r', '\n']).unwrap_or(rest.len())
        };
        let file = EmbedFile {
            ends: (row.keyed && !self.reading()).then(line_end),
            path: self.resources.file(name, row.origin),
            label: label.cloned().unwrap_or_default(),
            interactive: row.keyed,
            target,
        };
        Some(renderer(&file, window, cx))
    }

    fn render_embed(
        &mut self,
        embed: &Embed,
        base: usize,
        depth: u8,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut element = div()
            .id(("embed", base))
            .debug_selector(move || format!("embed-{depth}"))
            .w_full()
            .border_l_2()
            .border_color(cx.theme().border)
            .pl(px(12.));
        // As propriedades são da nota, não do trecho incorporado.
        let reading = self.reading();
        let shown = embed
            .units
            .iter()
            .filter(|unit| unit.kind != UnitKind::Frontmatter)
            .filter(|unit| !(reading && unit.in_comment));
        for (ix, unit) in shown.take(EMBED_LIMIT).enumerate() {
            let row = Row {
                source: &embed.source,
                unit,
                ix: base.wrapping_add(ix),
                revealed: false,
                keyed: false,
                depth,
                origin: embed.origin.as_ref(),
            };
            element = element.child(self.render_row(&row, window, cx));
        }
        element.into_any_element()
    }
}
