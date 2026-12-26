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
    use super::*;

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
