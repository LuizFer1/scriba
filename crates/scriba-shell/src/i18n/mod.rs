//! Textos da interface em pt-BR e inglês (D9).
//!
//! Cada idioma é um JSON plano `chave -> texto` embutido no binário
//! (`locales/*.json`). Trechos variáveis usam `{nome}`. Outros crates juntam
//! os textos deles com [`add`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{LazyLock, PoisonError, RwLock};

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

/// Os textos de um crate: um JSON plano por idioma.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Locales {
    pub pt_br: &'static str,
    pub en: &'static str,
}

const SHELL: Locales = Locales {
    pt_br: include_str!("../../locales/pt-BR.json"),
    en: include_str!("../../locales/en.json"),
};

type Table = BTreeMap<String, SharedString>;

/// Um texto nos dois idiomas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    pub pt_br: String,
    pub en: String,
}

#[derive(Default)]
struct Tables {
    pt_br: Table,
    en: Table,
    /// Já juntados: os plugins de um crate dividem os mesmos textos.
    added: Vec<Locales>,
}

thread_local! {
    /// Os textos de quem entrou com o app aberto, por dono. Ficam na thread da
    /// interface, a única que os mostra.
    static LENT: RefCell<BTreeMap<String, BTreeMap<String, Words>>> = RefCell::default();
}

impl Tables {
    fn add(&mut self, locales: Locales) {
        if self.added.contains(&locales) {
            return;
        }
        self.added.push(locales);
        self.pt_br.extend(parse(locales.pt_br));
        self.en.extend(parse(locales.en));
    }

    fn get(&self, lang: Lang) -> &Table {
        match lang {
            Lang::PtBr => &self.pt_br,
            Lang::En => &self.en,
        }
    }
}

static TABLES: LazyLock<RwLock<Tables>> = LazyLock::new(|| {
    let mut tables = Tables::default();
    tables.add(SHELL);
    RwLock::new(tables)
});

/// Junta os textos de um crate aos que já existem. Repetir não muda nada.
pub fn add(locales: Locales) {
    // Um cadeado envenenado é usado assim mesmo: juntar textos não deixa a
    // tabela pela metade de um jeito que impeça a leitura.
    TABLES
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .add(locales);
}

fn parse(source: &str) -> Table {
    // Arquivos embutidos: um erro aqui é de compilação e os testes o pegam.
    serde_json::from_str(source).unwrap_or_default()
}

/// Empresta os textos de `owner`. Nunca valem no lugar de um que já existe.
pub(crate) fn lend(owner: &str, texts: BTreeMap<String, Words>) {
    LENT.with_borrow_mut(|lent| lent.insert(owner.to_owned(), texts));
}

pub(crate) fn take_back(owner: &str) {
    LENT.with_borrow_mut(|lent| lent.remove(owner));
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
    let tables = TABLES.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(text) = tables.get(lang).get(key) {
        return text.clone();
    }
    LENT.with_borrow(|lent| {
        let text = lent.values().find_map(|texts| texts.get(key));
        let text = text.map(|words| match lang {
            Lang::PtBr => words.pt_br.as_str(),
            Lang::En => words.en.as_str(),
        });
        SharedString::from(text.unwrap_or(key).to_owned())
    })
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

/// `9,8 MB`, e em KB abaixo de um.
pub fn file_size(bytes: usize) -> String {
    let megabytes = bytes as f64 / f64::from(1 << 20);
    if megabytes < 1. {
        return format!("{} KB", bytes.div_ceil(1024));
    }
    let text = format!("{megabytes:.1} MB");
    text.replace('.', &t("settings.decimal_separator"))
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

    /// Todos os testes juntam o mesmo par: as tabelas são do processo inteiro.
    const EXTRA: Locales = Locales {
        pt_br: r#"{"test.extra": "A mais"}"#,
        en: r#"{"test.extra": "Extra"}"#,
    };

    #[test]
    fn an_added_key_appears_in_both_languages() {
        add(EXTRA);
        assert_eq!(t_in(Lang::PtBr, "test.extra").as_ref(), "A mais");
        assert_eq!(t_in(Lang::En, "test.extra").as_ref(), "Extra");
        for lang in Lang::ALL {
            assert_ne!(t_in(lang, "menu.open").as_ref(), "menu.open");
        }
    }

    #[test]
    fn a_file_size_reads_like_the_canvas() {
        // O separador depende do idioma em que o teste roda.
        assert_eq!(file_size(10_276_045).replace(',', "."), "9.8 MB");
        assert_eq!(file_size(2000), "2 KB");
    }

    #[test]
    fn adding_twice_changes_nothing() {
        let snapshot = || {
            let tables = TABLES.read().unwrap();
            (tables.pt_br.clone(), tables.en.clone())
        };
        add(EXTRA);
        let once = snapshot();
        add(EXTRA);
        assert_eq!(snapshot(), once);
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
