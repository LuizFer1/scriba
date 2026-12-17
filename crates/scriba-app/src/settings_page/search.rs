//! Palavras de busca dos itens: a busca do componente só olha o título e a
//! ajuda como aparecem, então aqui entram também o texto sem acento e o inglês.

use gpui_kit::SharedString;
use gpui_kit::component::setting::SettingItem;
use scriba_core::search::fold_text;

use crate::i18n::{Lang, language, t_in};

/// Título e ajuda no idioma atual e em inglês, cada um também sem acento.
fn keywords_in(current: Lang, title_key: &str, help_key: Option<&str>) -> Vec<SharedString> {
    let mut words = Vec::new();
    let langs = if current == Lang::En {
        vec![Lang::En]
    } else {
        vec![current, Lang::En]
    };
    for lang in langs {
        for key in std::iter::once(title_key).chain(help_key) {
            let text = t_in(lang, key);
            words.push(fold_text(&text).into());
            words.push(text);
        }
    }
    words
}

/// As palavras de um item sem título próprio, como os que se desenham à mão.
pub(super) fn keywords(title_key: &str, help_key: Option<&str>) -> Vec<SharedString> {
    keywords_in(language(), title_key, help_key)
}

pub(super) fn searchable(
    item: SettingItem,
    title_key: &str,
    help_key: Option<&str>,
) -> SettingItem {
    item.keywords(keywords(title_key, help_key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portuguese_items_also_match_without_accents_and_in_english() {
        let words = keywords_in(Lang::PtBr, "settings.code_font", None);
        let has = |text: &str| words.iter().any(|word| word == text);
        assert!(has("Fonte de código") && has("fonte de codigo"));
        assert!(has("Code font") && has("code font"));
    }
}
