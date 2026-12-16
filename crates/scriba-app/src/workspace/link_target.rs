//! Leitura pura dos alvos de link: o destino de um link escrito.

use scriba_core::links::percent_decode;

/// Para onde um link escrito aponta.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Destination {
    /// Endereço fora do vault (`https:`, `mailto:`...).
    External(String),
    /// Arquivo (vazio é a própria nota) e trecho: título ou `^bloco`.
    Internal {
        file: String,
        fragment: Option<String>,
    },
}

/// Se começa com um esquema de URL. Uma letra só é unidade do Windows.
fn has_scheme(text: &str) -> bool {
    text.split_once(':').is_some_and(|(scheme, _)| {
        scheme.len() > 1
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "+.-".contains(c))
    })
}

pub(crate) fn destination(target: &str, wiki: bool) -> Destination {
    let target = if wiki {
        // `[[nota|apelido]]`; em tabelas a barra vem escapada.
        let name = target.split('|').next().unwrap_or("");
        name.trim_end_matches('\\').trim().to_owned()
    } else {
        let raw = target.trim().trim_start_matches('<').trim_end_matches('>');
        if has_scheme(raw) {
            return Destination::External(raw.to_owned());
        }
        percent_decode(raw)
    };
    let (file, fragment) = match target.split_once('#') {
        Some((file, fragment)) => (file, Some(fragment.trim().to_owned())),
        None => (target.as_str(), None),
    };
    Destination::Internal {
        file: file.trim().to_owned(),
        fragment: fragment.filter(|fragment| !fragment.is_empty()),
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use super::{Destination, destination};

    fn internal(file: &str, fragment: Option<&str>) -> Destination {
        Destination::Internal {
            file: file.into(),
            fragment: fragment.map(str::to_owned),
        }
    }

    #[test]
    fn link_targets_are_split_into_file_and_fragment() {
        assert_eq!(destination("Nota", true), internal("Nota", None));
        assert_eq!(
            destination("a/Nota#Seção|x", true),
            internal("a/Nota", Some("Seção"))
        );
        assert_eq!(destination("Nota\\|apelido", true), internal("Nota", None));
        assert_eq!(destination("#^abc", true), internal("", Some("^abc")));
        assert_eq!(
            destination("a%20b.md#c", false),
            internal("a b.md", Some("c"))
        );
        assert_eq!(destination("<a b.md>", false), internal("a b.md", None));
        assert_eq!(
            destination("https://x.org/#y", false),
            Destination::External("https://x.org/#y".into())
        );
        assert_eq!(destination("C:\\x.md", false), internal("C:\\x.md", None));
    }
}
