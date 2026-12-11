//! Imagens e notas incorporadas.

use std::path::PathBuf;

use gpui_kit::component::{ActiveTheme as _, Icon, IconName};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::preview::{Image, UnitKind};

use super::Row;
use crate::editor::MarkdownEditor;
use crate::editor::resources::Embed;

const EMBED_LIMIT: usize = 100;
/// Até onde um embed pode conter outro.
const EMBED_DEPTH: u8 = 3;
/// Separa os identificadores dos elementos de cada embed.
const EMBED_IDS: usize = 1_000_003;

pub(super) fn is_image_path(target: &str) -> bool {
    let target = target.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".bmp"]
        .iter()
        .any(|extension| target.ends_with(extension))
}

/// Desfaz o `%XX` que o Obsidian grava em caminhos com espaços.
fn percent_decode(target: &str) -> String {
    let bytes = target.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while at < bytes.len() {
        let hex = bytes
            .get(at + 1..at + 3)
            .and_then(|pair| std::str::from_utf8(pair).ok())
            .and_then(|pair| u8::from_str_radix(pair, 16).ok());
        match hex {
            Some(byte) if bytes[at] == b'%' => {
                decoded.push(byte);
                at += 3;
            }
            _ => {
                decoded.push(bytes[at]);
                at += 1;
            }
        }
    }
    String::from_utf8(decoded).unwrap_or_else(|_| target.to_owned())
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
                img(path)
                    .max_w_full()
                    .rounded(px(6.))
                    .when_some(width, |this, width| this.w(px(width)))
                    .into_any_element()
            }
            None => missing(cx),
        }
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
        let shown = embed
            .units
            .iter()
            .filter(|unit| unit.kind != UnitKind::Frontmatter);
        for (ix, unit) in shown.take(EMBED_LIMIT).enumerate() {
            let row = Row {
                source: &embed.source,
                unit,
                ix: base.wrapping_add(ix),
                revealed: false,
                keyed: false,
                depth,
            };
            element = element.child(self.render_row(&row, window, cx));
        }
        element.into_any_element()
    }
}
