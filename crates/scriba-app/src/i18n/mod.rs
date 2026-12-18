//! Textos da interface em pt-BR e inglês (D9).
//!
//! Cada idioma é um JSON plano `chave -> texto` embutido no binário
//! (`locales/*.json`). Trechos variáveis usam `{nome}`.

use std::collections::BTreeMap;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicU8, Ordering};

use gpui_kit::SharedString;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    PtBr,
    En,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::PtBr, Lang::En];

    /// Código usado também pelos textos embutidos dos componentes.
    pub fn code(self) -> &'static str {
        match self {
            Lang::PtBr => "pt-BR",
            Lang::En => "en",
        }
    }

    /// Idioma a usar para um código de locale do sistema (`pt-BR`, `pt_PT.UTF-8`, `en-US`).
    pub fn from_locale(locale: &str) -> Lang {
        let mut chars = locale.chars();
        let prefix: String = chars.by_ref().take(2).collect();
        if prefix.eq_ignore_ascii_case("pt") && matches!(chars.next(), None | Some('-' | '_')) {
            Lang::PtBr
        } else {
            Lang::En
        }
    }

    /// Idioma do sistema operacional.
    pub fn system() -> Lang {
        sys_locale::get_locale().map_or(Lang::En, |locale| Lang::from_locale(&locale))
    }
}

fn table(lang: Lang) -> &'static BTreeMap<String, String> {
    static PT_BR: LazyLock<BTreeMap<String, String>> =
        LazyLock::new(|| parse(include_str!("../../locales/pt-BR.json")));
    static EN: LazyLock<BTreeMap<String, String>> =
        LazyLock::new(|| parse(include_str!("../../locales/en.json")));
    match lang {
        Lang::PtBr => &PT_BR,
        Lang::En => &EN,
    }
}

fn parse(source: &str) -> BTreeMap<String, String> {
    // Arquivos embutidos: um erro aqui é de compilação e os testes o pegam.
    serde_json::from_str(source).unwrap_or_default()
}

static CURRENT: AtomicU8 = AtomicU8::new(1);

/// Troca o idioma do aplicativo e dos textos dos componentes.
pub fn set_language(lang: Lang) {
    CURRENT.store(
        match lang {
            Lang::PtBr => 0,
            Lang::En => 1,
        },
        Ordering::Relaxed,
    );
    gpui_kit::component::set_locale(lang.code());
}

pub fn language() -> Lang {
    match CURRENT.load(Ordering::Relaxed) {
        0 => Lang::PtBr,
        _ => Lang::En,
    }
}

/// Texto de `key` no idioma pedido; a própria chave se ela não existir.
pub fn t_in(lang: Lang, key: &str) -> SharedString {
    match table(lang).get(key) {
        Some(text) => SharedString::from(text.as_str()),
        None => SharedString::from(key.to_owned()),
    }
}

/// Texto de `key` no idioma atual.
pub fn t(key: &str) -> SharedString {
    t_in(language(), key)
}

/// Como [`t`], substituindo `{nome}` pelos valores dados.
pub fn tf(key: &str, args: &[(&str, &str)]) -> SharedString {
    tf_in(language(), key, args)
}

/// `{key}.one` ou `{key}.other`, conforme `count`, com `{count}` preenchido.
pub fn tn(key: &str, count: usize) -> SharedString {
    let form = if count == 1 { "one" } else { "other" };
    tf(&format!("{key}.{form}"), &[("count", &count.to_string())])
}

/// Como [`tf`], no idioma pedido.
pub fn tf_in(lang: Lang, key: &str, args: &[(&str, &str)]) -> SharedString {
    fill(&t_in(lang, key), args).into()
}

fn fill(template: &str, args: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        out.push_str(&rest[..open]);
        let tail = &rest[open + 1..];
        let found = tail.find('}').and_then(|close| {
            args.iter()
                .find(|(name, _)| *name == &tail[..close])
                .map(|(_, value)| (close, *value))
        });
        match found {
            Some((close, value)) => {
                out.push_str(value);
                rest = &tail[close + 1..];
            }
            None => {
                out.push('{');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    fn keys(lang: Lang) -> BTreeSet<&'static str> {
        table(lang).keys().map(String::as_str).collect()
    }

    fn placeholders(text: &str) -> BTreeSet<String> {
        text.split('{')
            .skip(1)
            .filter_map(|part| part.split_once('}').map(|(name, _)| name.to_owned()))
            .collect()
    }

    #[test]
    fn both_languages_have_the_same_keys() {
        let missing_en: Vec<_> = keys(Lang::PtBr)
            .difference(&keys(Lang::En))
            .cloned()
            .collect();
        let missing_pt: Vec<_> = keys(Lang::En)
            .difference(&keys(Lang::PtBr))
            .cloned()
            .collect();
        assert!(missing_en.is_empty(), "faltam em en: {missing_en:?}");
        assert!(missing_pt.is_empty(), "faltam em pt-BR: {missing_pt:?}");
        assert!(!keys(Lang::En).is_empty());
    }

    #[test]
    fn no_text_is_empty_and_placeholders_match() {
        for (key, text) in table(Lang::En) {
            let other = &table(Lang::PtBr)[key];
            assert!(!text.trim().is_empty() && !other.trim().is_empty(), "{key}");
            assert_eq!(placeholders(text), placeholders(other), "{key}");
        }
    }

    /// Toda chave escrita no código (`t("..")`, `tf("..")`, `title: ".."`) existe.
    #[test]
    fn every_key_used_in_the_sources_exists() {
        fn visit(dir: &Path, found: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    // O editor é de outro módulo e tem os próprios textos.
                    if path
                        .file_name()
                        .is_some_and(|name| name != "editor" && name != "i18n")
                    {
                        visit(&path, found);
                    }
                    continue;
                }
                // Arquivos de teste irmãos (`tests.rs`, `*_tests.rs`) só têm chaves de mentira.
                let name = path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .unwrap_or("");
                if name == "tests.rs" || name.ends_with("_tests.rs") {
                    continue;
                }
                let source = std::fs::read_to_string(&path).unwrap();
                // Chaves de mentira dos testes não contam.
                let source = source.split("#[cfg(test)]").next().unwrap_or_default();
                for marker in ["t(\"", "tf(\"", "title_key: \""] {
                    for (at, _) in source.match_indices(marker) {
                        let before = source[..at].chars().next_back();
                        if marker.starts_with('t')
                            && marker != "title_key: \""
                            && before.is_some_and(|c| c.is_alphanumeric() || c == '_')
                        {
                            continue;
                        }
                        let rest = &source[at + marker.len()..];
                        if let Some((key, _)) = rest.split_once('"') {
                            found.push((key.to_owned(), path.display().to_string()));
                        }
                    }
                }
                // Chaves passadas adiante em vez de ir direto para `t`: itens de
                // menu e opções das configurações.
                for (marker, dots) in [("\"menu.", 1), ("\"settings.", 2)] {
                    for (at, _) in source.match_indices(marker) {
                        if let Some((key, _)) = source[at + 1..].split_once('"')
                            && key.matches('.').count() >= dots
                        {
                            found.push((key.to_owned(), path.display().to_string()));
                        }
                    }
                }
            }
        }
        let mut found = Vec::new();
        visit(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut found,
        );
        // Uma chave montada com `format!` (`area.{area}`) não é literal.
        let unknown: Vec<_> = found
            .iter()
            .filter(|(key, _)| !key.contains('{') && !table(Lang::En).contains_key(key))
            .collect();
        assert!(unknown.is_empty(), "chaves inexistentes: {unknown:?}");
    }

    #[test]
    fn system_locale_codes_map_to_a_language() {
        for code in ["pt-BR", "pt_BR.UTF-8", "pt", "PT-pt"] {
            assert_eq!(Lang::from_locale(code), Lang::PtBr, "{code}");
        }
        for code in ["en-US", "de-DE", "", "C"] {
            assert_eq!(Lang::from_locale(code), Lang::En, "{code}");
        }
    }

    #[test]
    fn a_missing_key_shows_itself() {
        assert_eq!(t_in(Lang::En, "no.such.key").as_ref(), "no.such.key");
    }

    #[test]
    fn placeholders_are_filled_once() {
        assert_eq!(
            fill("Apagar {name}?", &[("name", "a {name}")]),
            "Apagar a {name}?"
        );
        assert_eq!(fill("{a} e {b}", &[("a", "1"), ("b", "2")]), "1 e 2");
        assert_eq!(fill("sem nada", &[("a", "1")]), "sem nada");
    }
}
