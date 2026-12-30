//! Configuração e inspeção do editor.

use std::path::PathBuf;

use gpui_kit::*;
use scriba_core::preview;
use scriba_core::vault::VaultPath;

use crate::svg;
use crate::theme::metrics::CARET_WIDTH;

use super::{
    CodeRenderer, EditorAppearance, EditorLabels, EditorOptions, EmbedRenderer, EmbedSource,
    LeafStyle, MarkdownEditor,
};

impl MarkdownEditor {
    pub fn appearance(&self) -> &EditorAppearance {
        &self.appearance
    }

    pub fn set_appearance(&mut self, appearance: EditorAppearance, cx: &mut Context<Self>) {
        if appearance != self.appearance {
            self.appearance = appearance;
            self.list.remeasure();
            cx.notify();
        }
    }

    pub fn set_header(&mut self, header: Option<AnyView>, cx: &mut Context<Self>) {
        self.header = header;
        self.list.remeasure();
        cx.notify();
    }

    pub fn set_options(&mut self, options: EditorOptions, cx: &mut Context<Self>) {
        if options != self.options {
            self.options = options;
            self.list.remeasure();
            cx.notify();
        }
    }

    /// O editor aparece sobre um cartão, e não na área da nota.
    pub fn set_raised(&mut self) {
        self.raised = true;
    }

    /// O texto aparece inteiro, da altura dele, e parado: nada nele se edita, se
    /// clica nem abre.
    pub fn set_still(&mut self) {
        self.still = true;
    }

    /// Os títulos e os espaços são os de um cartão, e não os de uma nota.
    pub fn set_compact(&mut self, compact: bool, cx: &mut Context<Self>) {
        if compact != self.compact {
            self.compact = compact;
            self.list.remeasure();
            cx.notify();
        }
    }

    /// Textos que o editor mostra, vindos das traduções do app.
    pub fn set_labels(&mut self, labels: EditorLabels, cx: &mut Context<Self>) {
        if labels != self.labels {
            self.labels = labels;
            self.list.remeasure();
            cx.notify();
        }
    }

    /// A data de hoje (`AAAA-MM-DD`). Sem ela, nenhum prazo aparece vencido.
    pub fn set_today(&mut self, today: impl Into<SharedString>, cx: &mut Context<Self>) {
        let today = today.into();
        if today != self.today {
            self.today = today;
            self.list.remeasure();
            cx.notify();
        }
    }

    /// Como achar o arquivo de uma imagem local: recebe o caminho escrito na
    /// nota (já sem `%20`) e devolve o caminho no disco. É chamado uma vez por
    /// alvo; o resultado fica guardado até [`Self::invalidate_resources`].
    /// Endereços remotos nunca são carregados.
    pub fn set_image_resolver(&mut self, resolver: impl Fn(&str) -> Option<PathBuf> + 'static) {
        self.resources.set_image_resolver(resolver);
        self.list.remeasure();
    }

    /// Como obter o Markdown de um `![[nota]]`: recebe o alvo escrito e devolve
    /// o texto, com a nota de onde veio se ela tiver outra pasta. Também é
    /// chamado uma vez por alvo.
    pub fn set_embed_resolver<S: Into<EmbedSource>>(
        &mut self,
        resolver: impl Fn(&str) -> Option<S> + 'static,
    ) {
        self.resources.set_embed_resolver(resolver);
        self.list.remeasure();
    }

    /// Como achar no vault o arquivo de um embed desenhado por
    /// [`Self::set_embed_renderer`]: recebe o caminho escrito (já sem `%20`).
    pub fn set_file_resolver(
        &mut self,
        resolver: impl Fn(&str, Option<&VaultPath>) -> Option<VaultPath> + 'static,
    ) {
        self.resources.set_file_resolver(resolver);
        self.list.remeasure();
    }

    /// Desenha com `renderer` os arquivos embutidos com a extensão `extension`.
    pub fn set_embed_renderer(&mut self, extension: &str, renderer: EmbedRenderer) {
        self.resources.set_embed_renderer(extension, renderer);
        self.list.remeasure();
    }

    /// Desenha os blocos de código de `language` com `renderer` quando não
    /// estão revelados; o texto da nota não muda.
    pub fn set_code_renderer(&mut self, language: impl Into<String>, renderer: CodeRenderer) {
        self.resources
            .set_code_renderer(language.into(), renderer, false);
        self.list.remeasure();
    }

    /// Como [`Self::set_code_renderer`], mas o desenho acompanha a digitação:
    /// no Live, o bloco revelado mostra o código com o desenho embaixo.
    pub fn set_live_code_renderer(&mut self, language: impl Into<String>, renderer: CodeRenderer) {
        self.resources
            .set_code_renderer(language.into(), renderer, true);
        self.list.remeasure();
    }

    /// Esquece quem desenha blocos de código e arquivos embutidos: até outro
    /// se instalar, eles aparecem como texto.
    pub fn clear_renderers(&mut self) {
        self.resources.clear_renderers();
        self.list.remeasure();
    }

    /// Refaz o desenho dos blocos de código, para quando o que um renderizador
    /// mostra mudou.
    pub fn refresh_code_views(&mut self, cx: &mut Context<Self>) {
        self.list.remeasure();
        cx.notify();
    }

    /// Esquece imagens e embeds já resolvidos, para quando os arquivos mudam
    /// (inclusive os que antes não existiam).
    pub fn invalidate_resources(&mut self, cx: &mut Context<Self>) {
        for path in self.resources.clear() {
            svg::forget(&path, cx);
        }
        self.list.remeasure();
        cx.notify();
    }

    /// Retângulo, em coordenadas da janela, onde fica o cursor na posição
    /// `offset`, se ela foi desenhada no último quadro. Serve para ancorar
    /// popups no texto.
    pub fn bounds_for_offset(&self, offset: usize) -> Option<Bounds<Pixels>> {
        if self.frame.revision != self.revision {
            return None;
        }
        let unit = preview::unit_at(&self.units, offset);
        // Numa tabela há uma folha por célula; as outras unidades têm uma só.
        let (key, text) = self
            .frame
            .texts
            .iter()
            .filter(|(key, _)| (**key >> 32) as usize == unit)
            .filter(|(_, text)| text.display.source_range().start <= offset)
            .max_by_key(|(_, text)| text.display.source_range().start)?;
        let geometry = self.frame.geometry.get(key)?;
        let position = geometry.position_for_index(text.display.to_display(offset));
        Some(Bounds::new(
            position,
            size(px(CARET_WIDTH), geometry.line_height()),
        ))
    }

    /// O texto exibido por cada folha do último quadro, em ordem.
    pub fn displayed_texts(&self) -> Vec<String> {
        let mut leaves: Vec<_> = self.frame.texts.iter().collect();
        leaves.sort_by_key(|(key, _)| **key);
        leaves
            .into_iter()
            .map(|(_, leaf)| leaf.display.text.clone())
            .collect()
    }

    /// O texto exibido, as cores e os realces de cada folha do último quadro,
    /// em ordem.
    pub fn leaf_styles(&self) -> Vec<LeafStyle> {
        let mut leaves: Vec<_> = self.frame.texts.iter().collect();
        leaves.sort_by_key(|(key, _)| **key);
        leaves
            .into_iter()
            .map(|(_, leaf)| LeafStyle {
                text: leaf.display.text.clone(),
                colors: leaf.colors.clone(),
                highlights: leaf.highlights.clone(),
            })
            .collect()
    }

    /// Se o cursor está na fase visível do piscar.
    pub fn caret_visible(&self) -> bool {
        self.caret_visible
    }
}
