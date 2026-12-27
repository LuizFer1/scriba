//! Imagens e notas embutidas: os resolvedores do app e o que já responderam.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::SharedString;
use scriba_core::preview::{self, Unit};
use scriba_core::vault::VaultPath;

use super::MarkdownEditor;
use super::render::{CodeRenderer, EmbedRenderer};

type ImageResolver = Box<dyn Fn(&str) -> Option<PathBuf>>;
type EmbedResolver = Box<dyn Fn(&str) -> Option<EmbedSource>>;
/// Recebe o alvo escrito e a nota embutida onde está escrito (`None` é a nota
/// aberta).
type FileResolver = Box<dyn Fn(&str, Option<&VaultPath>) -> Option<VaultPath>>;
/// Recebe o alvo escrito, se é um wikilink e a nota embutida onde está escrito
/// (`None` é a nota aberta).
type LinkResolver = Box<dyn Fn(&str, bool, Option<&VaultPath>) -> bool>;

/// Alvo, se é wikilink e a nota embutida onde está escrito.
type LinkKey = (String, bool, Option<VaultPath>);

/// Alvo e a nota embutida onde está escrito.
type FileKey = (String, Option<VaultPath>);

/// O Markdown de uma nota embutida e de onde ele veio.
pub struct EmbedSource {
    pub text: String,
    /// A nota de onde o texto veio, de onde seus links se resolvem.
    pub origin: Option<VaultPath>,
}

impl From<String> for EmbedSource {
    fn from(text: String) -> Self {
        Self { text, origin: None }
    }
}

/// Uma nota embutida, já dividida em unidades.
pub(super) struct Embed {
    pub source: SharedString,
    pub units: Vec<Unit>,
    pub origin: Option<VaultPath>,
}

/// Respostas negativas também ficam guardadas.
#[derive(Default)]
pub(super) struct Resources {
    image_resolver: Option<ImageResolver>,
    embed_resolver: Option<EmbedResolver>,
    link_resolver: Option<LinkResolver>,
    file_resolver: Option<FileResolver>,
    files: RefCell<HashMap<FileKey, Option<VaultPath>>>,
    images: RefCell<HashMap<String, Option<PathBuf>>>,
    embeds: RefCell<HashMap<String, Option<Rc<Embed>>>>,
    links: RefCell<HashMap<LinkKey, bool>>,
    code_renderers: HashMap<String, Registered>,
    /// Por extensão, em minúsculas.
    embed_renderers: HashMap<String, EmbedRenderer>,
}

struct Registered {
    renderer: CodeRenderer,
    /// Desenha também o bloco revelado, enquanto se digita nele.
    live: bool,
}

impl Resources {
    pub fn set_image_resolver(&mut self, resolver: impl Fn(&str) -> Option<PathBuf> + 'static) {
        self.image_resolver = Some(Box::new(resolver));
        self.images.get_mut().clear();
    }

    pub fn set_embed_resolver<S: Into<EmbedSource>>(
        &mut self,
        resolver: impl Fn(&str) -> Option<S> + 'static,
    ) {
        self.embed_resolver = Some(Box::new(move |target| resolver(target).map(Into::into)));
        self.embeds.get_mut().clear();
    }

    pub fn set_link_resolver(
        &mut self,
        resolver: impl Fn(&str, bool, Option<&VaultPath>) -> bool + 'static,
    ) {
        self.link_resolver = Some(Box::new(resolver));
        self.links.get_mut().clear();
    }

    pub fn set_file_resolver(
        &mut self,
        resolver: impl Fn(&str, Option<&VaultPath>) -> Option<VaultPath> + 'static,
    ) {
        self.file_resolver = Some(Box::new(resolver));
        self.files.get_mut().clear();
    }

    pub fn file(&self, target: &str, origin: Option<&VaultPath>) -> Option<VaultPath> {
        let resolver = self.file_resolver.as_ref()?;
        let key = (target.to_owned(), origin.cloned());
        if let Some(found) = self.files.borrow().get(&key) {
            return found.clone();
        }
        let found = resolver(target, origin);
        self.files.borrow_mut().insert(key, found.clone());
        found
    }

    pub fn set_embed_renderer(&mut self, extension: &str, renderer: EmbedRenderer) {
        self.embed_renderers
            .insert(extension.to_lowercase(), renderer);
    }

    /// Quem desenha o arquivo de `name`, pela extensão: entre duas que servem,
    /// como `md` e `excalidraw.md`, a mais longa.
    pub fn embed_renderer(&self, name: &str) -> Option<EmbedRenderer> {
        let name = name.to_lowercase();
        let serving = self.embed_renderers.iter().filter(|(extension, _)| {
            let rest = name.strip_suffix(extension.as_str());
            rest.is_some_and(|rest| rest.ends_with('.'))
        });
        let (_, renderer) = serving.max_by_key(|(extension, _)| extension.len())?;
        Some(renderer.clone())
    }

    /// Se o link leva a algum lugar; sem resolvedor, todos levam.
    pub fn link_resolves(&self, target: &str, wiki: bool, origin: Option<&VaultPath>) -> bool {
        let Some(resolver) = self.link_resolver.as_ref() else {
            return true;
        };
        let key = (target.to_owned(), wiki, origin.cloned());
        if let Some(found) = self.links.borrow().get(&key) {
            return *found;
        }
        let found = resolver(target, wiki, origin);
        self.links.borrow_mut().insert(key, found);
        found
    }

    pub fn set_code_renderer(&mut self, language: String, renderer: CodeRenderer, live: bool) {
        self.code_renderers
            .insert(language, Registered { renderer, live });
    }

    pub fn clear_renderers(&mut self) {
        self.code_renderers.clear();
        self.embed_renderers.clear();
    }

    pub fn code_renderer(&self, language: &str) -> Option<CodeRenderer> {
        let found = self.code_renderers.get(language)?;
        Some(found.renderer.clone())
    }

    /// O renderizador da linguagem, só se ele acompanha a digitação.
    pub fn live_code_renderer(&self, language: &str) -> Option<CodeRenderer> {
        let found = self
            .code_renderers
            .get(language)
            .filter(|found| found.live)?;
        Some(found.renderer.clone())
    }

    pub fn image(&self, target: &str) -> Option<PathBuf> {
        let resolver = self.image_resolver.as_ref()?;
        if let Some(found) = self.images.borrow().get(target) {
            return found.clone();
        }
        let found = resolver(target);
        self.images
            .borrow_mut()
            .insert(target.to_owned(), found.clone());
        found
    }

    pub fn embed(&self, target: &str) -> Option<Rc<Embed>> {
        let resolver = self.embed_resolver.as_ref()?;
        if let Some(found) = self.embeds.borrow().get(target) {
            return found.clone();
        }
        let found = resolver(target).map(|EmbedSource { mut text, origin }| {
            // A quebra no fim do arquivo viraria uma linha vazia sob o embed.
            text.truncate(text.trim_end().len());
            let units = preview::units(&text);
            Rc::new(Embed {
                source: text.into(),
                units,
                origin,
            })
        });
        self.embeds
            .borrow_mut()
            .insert(target.to_owned(), found.clone());
        found
    }

    /// Descarta o que foi guardado e devolve os arquivos de imagem, para a
    /// interface soltar o que tiver decodificado.
    pub fn clear(&mut self) -> Vec<PathBuf> {
        self.embeds.get_mut().clear();
        self.links.get_mut().clear();
        self.files.get_mut().clear();
        self.images
            .get_mut()
            .drain()
            .filter_map(|(_, path)| path)
            .collect()
    }
}

impl MarkdownEditor {
    /// Como saber se um link leva a algum lugar: recebe o alvo escrito e se é
    /// um wikilink. Também é chamado uma vez por alvo, até
    /// [`Self::invalidate_resources`]. Sem resolvedor, todo link resolve.
    pub fn set_link_resolver(
        &mut self,
        resolver: impl Fn(&str, bool, Option<&VaultPath>) -> bool + 'static,
    ) {
        self.resources.set_link_resolver(resolver);
    }

    /// Se um link com este texto, dentro de uma nota embutida, foi desenhado sem
    /// destino no último quadro.
    pub fn embedded_link_is_missing(&self, label: &str) -> bool {
        self.frame.revision == self.revision
            && self
                .frame
                .texts
                .iter()
                .filter(|(key, _)| *key >> 63 == 1)
                .flat_map(|(_, text)| text.missing.iter().map(move |range| (text, range)))
                .any(|(text, range)| {
                    text.display.text.get(
                        text.display.to_display(range.start)..text.display.to_display(range.end),
                    ) == Some(label)
                })
    }

    /// Se o link que cobre `offset` foi desenhado, no último quadro, sem
    /// destino.
    pub fn link_is_missing_at(&self, offset: usize) -> bool {
        self.frame.revision == self.revision
            && self
                .frame
                .texts
                .values()
                .any(|text| text.missing.iter().any(|range| range.contains(&offset)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_answers_are_cached_until_cleared() {
        let calls = Rc::new(std::cell::Cell::new(0));
        let counted = calls.clone();
        let mut resources = Resources::default();
        assert!(resources.link_resolves("sem resolvedor", true, None));
        resources.set_link_resolver(move |target, _, _| {
            counted.set(counted.get() + 1);
            target == "existe"
        });
        assert!(resources.link_resolves("existe", true, None));
        assert!(resources.link_resolves("existe", true, None));
        assert!(!resources.link_resolves("falta", true, None));
        assert_eq!(calls.get(), 2);
        // O mesmo alvo como link Markdown é outra pergunta.
        assert!(resources.link_resolves("existe", false, None));
        assert_eq!(calls.get(), 3);
        resources.clear();
        assert!(resources.link_resolves("existe", true, None));
        assert_eq!(calls.get(), 4);
    }

    #[test]
    fn an_embed_has_no_empty_line_for_the_final_newline() {
        let mut resources = Resources::default();
        resources.set_embed_resolver(|_| {
            Some(
                "um

dois
"
                .to_owned(),
            )
        });
        let embed = resources.embed("nota");
        let found = embed.map(|embed| (embed.source.to_string(), embed.units.len()));
        assert_eq!(
            found,
            Some((
                "um

dois"
                    .to_owned(),
                3
            ))
        );
    }
}
