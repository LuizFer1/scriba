//! O registro: os dois finais de nome como tipos de arquivo e o que cada janela
//! monta para desenhar os embutidos e exportá-los.

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::HashSet;

use gpui_kit::assets::IconName;
use gpui_kit::*;
use scriba_core::blocks::BlockResult;
use scriba_core::vault::VaultPath;
use scriba_shell::editor::MarkdownEditor;
use scriba_shell::i18n::t;
use scriba_shell::plugins::Registrar;
use scriba_shell::workspace::blocks::{BlockContext, BlockExporter, BlockHost, register_blocks};
use scriba_shell::workspace::file_kinds::{FileKind, fenced, register_file_kind};

use crate::commands::{EMPTY, SUFFIX};
use crate::embed::{Embeds, export};
use crate::paint::bundled_fonts;
use crate::{board, files};

/// Os finais de nome de um desenho.
const SUFFIXES: [&str; 2] = ["excalidraw", SUFFIX];
/// A linguagem do bloco em que um embed do desenho vira na exportação.
const LANGUAGE: &str = "excalidraw";

pub fn register(cx: &mut Registrar) {
    for suffix in SUFFIXES {
        register_file_kind(
            cx,
            FileKind {
                suffix,
                icon: IconName::Shapes,
                open: board::open,
                embed: |content| fenced(LANGUAGE, content),
                empty: if suffix == SUFFIX { EMPTY } else { "" },
                named_when_off: true,
            },
        );
    }
    register_blocks(cx, |context: &BlockContext, cx| {
        let panel = context.panel.clone();
        Box::new(Host(cx.new(|cx| Embeds::new(panel, cx))))
    });
    board::bind_keys(cx);
    // Sem elas o campo de texto usa a fonte do sistema; o desenho não muda.
    let fonts = bundled_fonts().map(Cow::Borrowed);
    let _ = cx.text_system().add_fonts(fonts.into());
}

struct Host(Entity<Embeds>);

impl BlockHost for Host {
    /// O editor se refaz quando um desenho chega.
    fn install(&self, tab: u64, editor: &Entity<MarkdownEditor>, cx: &mut App) {
        let renderer = Embeds::renderer(&self.0, tab);
        editor.update(cx, |editor, cx| {
            for suffix in self.extensions() {
                editor.set_embed_renderer(suffix, renderer.clone());
            }
            cx.observe(&self.0, |editor, _, cx| editor.refresh_code_views(cx))
                .detach();
        });
    }

    fn extensions(&self) -> &'static [&'static str] {
        &SUFFIXES
    }

    fn keep_tabs(&self, tabs: &[u64], cx: &mut App) {
        let open: HashSet<u64> = tabs.iter().copied().collect();
        self.0.update(cx, |embeds, cx| embeds.keep(&open, cx));
    }

    fn exporters<'a>(&self, cx: &'a App) -> Vec<(&'static str, BlockExporter<'a>)> {
        let panel = self.0.read(cx).panel().clone();
        let count = Cell::new(0);
        let run = move |body: &str, _: &VaultPath| {
            let nth = count.replace(count.get() + 1);
            let vault = panel.vault.read(cx).fs.as_ref();
            let data = panel.index.read(cx).data();
            let label = t("draw.label").to_string();
            match vault {
                Some(fs) => export(body, nth, label, |scene| {
                    files::find(&files::names(scene), &data, fs.vault())
                }),
                None => BlockResult::Unavailable(t("export.unavailable").to_string()),
            }
        };
        vec![(LANGUAGE, Box::new(run))]
    }

    fn entity(&self) -> AnyEntity {
        self.0.clone().into_any()
    }
}
