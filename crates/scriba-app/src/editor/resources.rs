//! Imagens e notas embutidas: os resolvedores do app e o que já responderam.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::SharedString;
use scriba_core::preview::{self, Unit};

use super::MarkdownEditor;

type ImageResolver = Box<dyn Fn(&str) -> Option<PathBuf>>;
type EmbedResolver = Box<dyn Fn(&str) -> Option<String>>;
/// Recebe o alvo escrito e se é um wikilink.
type LinkResolver = Box<dyn Fn(&str, bool) -> bool>;

/// Uma nota embutida, já dividida em unidades.
pub(super) struct Embed {
    pub source: SharedString,
    pub units: Vec<Unit>,
}

/// Respostas negativas também ficam guardadas.
#[derive(Default)]
pub(super) struct Resources {
    image_resolver: Option<ImageResolver>,
    embed_resolver: Option<EmbedResolver>,
    link_resolver: Option<LinkResolver>,
    images: RefCell<HashMap<String, Option<PathBuf>>>,
    embeds: RefCell<HashMap<String, Option<Rc<Embed>>>>,
    links: RefCell<HashMap<(String, bool), bool>>,
}

impl Resources {
    pub fn set_image_resolver(&mut self, resolver: impl Fn(&str) -> Option<PathBuf> + 'static) {
        self.image_resolver = Some(Box::new(resolver));
        self.images.get_mut().clear();
    }

    pub fn set_embed_resolver(&mut self, resolver: impl Fn(&str) -> Option<String> + 'static) {
        self.embed_resolver = Some(Box::new(resolver));
        self.embeds.get_mut().clear();
    }

    pub fn set_link_resolver(&mut self, resolver: impl Fn(&str, bool) -> bool + 'static) {
        self.link_resolver = Some(Box::new(resolver));
        self.links.get_mut().clear();
    }

    /// Se o link leva a algum lugar; sem resolvedor, todos levam.
    pub fn link_resolves(&self, target: &str, wiki: bool) -> bool {
        let Some(resolver) = self.link_resolver.as_ref() else {
            return true;
        };
        let key = (target.to_owned(), wiki);
        if let Some(found) = self.links.borrow().get(&key) {
            return *found;
        }
        let found = resolver(target, wiki);
        self.links.borrow_mut().insert(key, found);
        found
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
        let found = resolver(target).map(|mut source| {
            // A quebra no fim do arquivo viraria uma linha vazia sob o embed.
            source.truncate(source.trim_end().len());
            let units = preview::units(&source);
            Rc::new(Embed {
                source: source.into(),
                units,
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
    pub fn set_link_resolver(&mut self, resolver: impl Fn(&str, bool) -> bool + 'static) {
        self.resources.set_link_resolver(resolver);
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
        assert!(resources.link_resolves("sem resolvedor", true));
        resources.set_link_resolver(move |target, _| {
            counted.set(counted.get() + 1);
            target == "existe"
        });
        assert!(resources.link_resolves("existe", true));
        assert!(resources.link_resolves("existe", true));
        assert!(!resources.link_resolves("falta", true));
        assert_eq!(calls.get(), 2);
        // O mesmo alvo como link Markdown é outra pergunta.
        assert!(resources.link_resolves("existe", false));
        assert_eq!(calls.get(), 3);
        resources.clear();
        assert!(resources.link_resolves("existe", true));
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
