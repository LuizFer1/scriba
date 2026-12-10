//! Imagens e notas embutidas: os resolvedores do app e o que já responderam.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::SharedString;
use scriba_core::preview::{self, Unit};

type ImageResolver = Box<dyn Fn(&str) -> Option<PathBuf>>;
type EmbedResolver = Box<dyn Fn(&str) -> Option<String>>;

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
    images: RefCell<HashMap<String, Option<PathBuf>>>,
    embeds: RefCell<HashMap<String, Option<Rc<Embed>>>>,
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
        self.images
            .get_mut()
            .drain()
            .filter_map(|(_, path)| path)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
