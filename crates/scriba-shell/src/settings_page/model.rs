//! O que cada página tem: seções de linhas, cada linha com as palavras pelas
//! quais a busca a acha. Só a página aberta é desenhada; as outras só filtram.

use gpui_kit::assets::IconName;
use gpui_kit::{AnyElement, App, IntoElement, SharedString, Window};
use scriba_core::search::fold_text;

use super::registry::Group;
use crate::i18n::{Lang, language, t, t_in};
use crate::theme::metrics::{SETTINGS_EXPLAINED_TOP, SPACE_6};

/// Desenha uma parte da página quando ela está aberta.
pub(super) type Build = Box<dyn FnOnce(&mut Window, &mut App) -> AnyElement>;

pub(super) fn build<E: IntoElement>(
    draw: impl FnOnce(&mut Window, &mut App) -> E + 'static,
) -> Build {
    Box::new(move |window, cx| draw(window, cx).into_any_element())
}

pub struct Row {
    words: Vec<SharedString>,
    pub(super) build: Build,
}

impl Row {
    pub fn new<E: IntoElement>(
        words: Vec<SharedString>,
        draw: impl FnOnce(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self {
            words,
            build: build(draw),
        }
    }

    /// A linha padrão: rótulo, ajuda e o controle à direita.
    pub fn option<E: IntoElement>(
        title_key: &'static str,
        help_key: Option<&'static str>,
        control: impl FnOnce(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        Self::new(keywords(title_key, help_key), move |window, cx| {
            let help = help_key.map(|key| super::parts::help(t(key), cx).into_any_element());
            let control = control(window, cx).into_any_element();
            super::parts::option_row(t(title_key), help, control, cx)
        })
    }
}

pub struct Section {
    pub(super) title_key: Option<&'static str>,
    /// O que vai ao lado do título ("definido em theme.json", um campo de busca).
    pub(super) badge: Option<Build>,
    /// O que a seção faz, sob o título.
    pub(super) help_key: Option<&'static str>,
    /// Uma ressalva sobre as linhas, sob o cartão.
    pub(super) note_key: Option<&'static str>,
    pub(super) rows: Vec<Row>,
    /// Num cartão com divisores; sem ele, as linhas ficam soltas (os cartões de tema).
    pub(super) framed: bool,
    /// A margem acima do título.
    pub(super) top: f32,
}

impl Section {
    pub fn card(title_key: &'static str, rows: Vec<Row>) -> Self {
        Self {
            title_key: Some(title_key),
            badge: None,
            help_key: None,
            note_key: None,
            rows,
            framed: true,
            top: SPACE_6,
        }
    }

    pub fn bare(title_key: Option<&'static str>, rows: Vec<Row>) -> Self {
        Self {
            title_key,
            badge: None,
            help_key: None,
            note_key: None,
            rows,
            framed: false,
            top: SPACE_6,
        }
    }

    pub fn top(mut self, top: f32) -> Self {
        self.top = top;
        self
    }

    /// Explica a seção antes das linhas, e o que elas não dizem, depois.
    pub fn explained(mut self, help_key: &'static str, note_key: Option<&'static str>) -> Self {
        (self.help_key, self.note_key) = (Some(help_key), note_key);
        self.top(SETTINGS_EXPLAINED_TOP)
    }

    /// Uma ressalva sob o cartão.
    pub fn note(mut self, note_key: &'static str) -> Self {
        self.note_key = Some(note_key);
        self
    }

    pub fn badge<E: IntoElement>(
        mut self,
        draw: impl FnOnce(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.badge = Some(build(draw));
        self
    }
}

pub struct Page {
    pub(super) title_key: &'static str,
    pub(super) icon: IconName,
    /// O grupo do menu; quem monta o menu preenche.
    pub(super) group: Group,
    /// O ponto de "atualização pronta" no menu.
    pub(super) dot: bool,
    /// Na linha do título, à direita dele, no resto da largura.
    pub(super) header: Option<Build>,
    /// Sob o título, antes das seções (o aviso de escopo, a barra dos atalhos).
    pub(super) lead: Option<Build>,
    pub(super) sections: Vec<Section>,
    /// A coluna da direita, com a altura em que começa.
    pub(super) aside: Option<(f32, Build)>,
    /// Sem coluna da direita, a de opções ocupa a largura toda (os atalhos).
    pub(super) wide: bool,
}

impl Page {
    pub fn new(title_key: &'static str, icon: IconName, sections: Vec<Section>) -> Self {
        Self {
            title_key,
            icon,
            group: Group::General,
            dot: false,
            header: None,
            lead: None,
            sections,
            aside: None,
            wide: false,
        }
    }

    pub(super) fn wide(mut self) -> Self {
        self.wide = true;
        self
    }

    pub(super) fn group(mut self, group: Group) -> Self {
        self.group = group;
        self
    }

    pub(super) fn dot(mut self, dot: bool) -> Self {
        self.dot = dot;
        self
    }

    pub fn header<E: IntoElement>(
        mut self,
        draw: impl FnOnce(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.header = Some(build(draw));
        self
    }

    pub fn lead<E: IntoElement>(
        mut self,
        draw: impl FnOnce(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.lead = Some(build(draw));
        self
    }

    pub fn aside<E: IntoElement>(
        mut self,
        top: f32,
        draw: impl FnOnce(&mut Window, &mut App) -> E + 'static,
    ) -> Self {
        self.aside = Some((top, build(draw)));
        self
    }

    /// Se a busca acha algo nela.
    pub(super) fn finds(&self, query: &str) -> bool {
        titled(self.title_key, query)
            || self.sections.iter().any(|section| {
                section.title_key.is_some_and(|key| titled(key, query))
                    || section.rows.iter().any(|row| matches(&row.words, query))
            })
    }

    /// Só as linhas que a busca acha; uma página ou seção achada pelo título
    /// fica inteira. `None` se nada sobra.
    pub(super) fn filtered(mut self, query: &str) -> Option<Self> {
        if titled(self.title_key, query) {
            return Some(self);
        }
        self.sections.retain_mut(|section| {
            if !section.title_key.is_some_and(|key| titled(key, query)) {
                section.rows.retain(|row| matches(&row.words, query));
            }
            !section.rows.is_empty()
        });
        (!self.sections.is_empty()).then_some(self)
    }
}

/// Se alguma das palavras tem o texto buscado, sem acento nem maiúscula.
pub(super) fn matches(words: &[SharedString], query: &str) -> bool {
    let query = fold_text(query.trim());
    words.iter().any(|word| fold_text(word).contains(&query))
}

/// Se o texto buscado está no título; a busca vazia acha tudo.
pub(super) fn titled(title_key: &str, query: &str) -> bool {
    matches(&keywords(title_key, None), query)
}

/// Título e ajuda no idioma atual e em inglês: a busca acha nos dois.
fn keywords_in(current: Lang, title_key: &str, help_key: Option<&str>) -> Vec<SharedString> {
    let langs: &[Lang] = if current == Lang::En {
        &[Lang::En]
    } else {
        &[current, Lang::En]
    };
    langs
        .iter()
        .flat_map(|lang| {
            std::iter::once(title_key)
                .chain(help_key)
                .map(|key| t_in(*lang, key))
        })
        .collect()
}

pub fn keywords(title_key: &str, help_key: Option<&str>) -> Vec<SharedString> {
    keywords_in(language(), title_key, help_key)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(words: Vec<SharedString>) -> Page {
        let row = Row::new(words, |_, _| gpui_kit::div());
        Page::new("x", IconName::Settings, vec![Section::card("x", vec![row])])
    }

    #[test]
    fn words_come_in_the_current_language_and_in_english() {
        let words = keywords_in(Lang::PtBr, "settings.code_font", None);
        assert!(words.contains(&t_in(Lang::PtBr, "settings.code_font")));
        assert!(words.contains(&t_in(Lang::En, "settings.code_font")));
    }

    #[test]
    fn the_search_ignores_accents_and_case() {
        let words = || vec![SharedString::from("Fonte de Código")];
        assert!(page(words()).filtered("codigo").is_some());
        assert!(page(words()).filtered("CÓDIGO").is_some());
        assert!(page(words()).filtered("tema").is_none());
        assert!(page(words()).filtered("  ").is_some());
    }
}
