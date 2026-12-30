//! As tabelas de textos e os fontes, lidos pelo caminho: vale para qualquer
//! crate da lista, sem depender do que o binário embute.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Os textos comuns, que os fontes de qualquer crate podem usar.
const SHELL: &str = "scriba-shell";

/// Crates cujos textos e fontes são conferidos.
const CRATES: &[&str] = &[
    SHELL,
    "scriba-app",
    "plugins/notes",
    "plugins/bases",
    "plugins/tasks",
    "plugins/graph",
    "plugins/tracking",
    "plugins/calendar",
    "plugins/timers",
    "plugins/mermaid",
    "plugins/audio",
    "plugins/git",
    "plugins/draw",
    "plugins/community",
];

/// Quantas chaves há em cada idioma, somando os crates.
const TOTAL_KEYS: usize = 2062;

const LANGS: [&str; 2] = ["pt-BR", "en"];

type Table = BTreeMap<String, String>;

fn crate_dir(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name)
}

fn table(name: &str, lang: &str) -> Table {
    let path = crate_dir(name).join("locales").join(format!("{lang}.json"));
    let source = std::fs::read_to_string(&path).unwrap();
    serde_json::from_str(&source).unwrap()
}

fn placeholders(text: &str) -> BTreeSet<String> {
    text.split('{')
        .skip(1)
        .filter_map(|part| part.split_once('}').map(|(name, _)| name.to_owned()))
        .collect()
}

#[test]
fn both_languages_have_the_same_keys() {
    for name in CRATES {
        let [portuguese, english] =
            LANGS.map(|lang| table(name, lang).into_keys().collect::<BTreeSet<_>>());
        let missing_en: Vec<_> = portuguese.difference(&english).collect();
        let missing_pt: Vec<_> = english.difference(&portuguese).collect();
        assert!(
            missing_en.is_empty(),
            "{name}: faltam em en: {missing_en:?}"
        );
        assert!(
            missing_pt.is_empty(),
            "{name}: faltam em pt-BR: {missing_pt:?}"
        );
        assert!(!english.is_empty(), "{name}");
    }
}

#[test]
fn no_text_is_empty_and_placeholders_match() {
    for name in CRATES {
        let [portuguese, english] = LANGS.map(|lang| table(name, lang));
        for (key, text) in &english {
            let other = &portuguese[key];
            assert!(!text.trim().is_empty() && !other.trim().is_empty(), "{key}");
            assert_eq!(placeholders(text), placeholders(other), "{key}");
        }
    }
}

/// As tabelas se somam ao iniciar: uma chave repetida esconderia a outra.
#[test]
fn no_key_is_in_two_crates() {
    for lang in LANGS {
        let mut owners = BTreeMap::new();
        for name in CRATES {
            for key in table(name, lang).into_keys() {
                if let Some(first) = owners.insert(key.clone(), name) {
                    panic!("{lang}: {key} está em {first} e em {name}");
                }
            }
        }
        assert_eq!(owners.len(), TOTAL_KEYS, "{lang}");
    }
}

/// As chaves escritas nos fontes de `dir`, cada uma com o arquivo.
fn used_keys(dir: &Path, found: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            // O editor é de outro módulo e tem os próprios textos.
            if path
                .file_name()
                .is_some_and(|name| name != "editor" && name != "i18n")
            {
                used_keys(&path, found);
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

/// Toda chave escrita no código (`t("..")`, `tf("..")`, `title: ".."`) existe no
/// próprio crate ou no shell.
#[test]
fn every_key_used_in_the_sources_exists() {
    let shell = table(SHELL, "en");
    for name in CRATES {
        let mut found = Vec::new();
        used_keys(&crate_dir(name).join("src"), &mut found);
        // Uma chave montada com `format!` (`area.{area}`) não é literal.
        let own = table(name, "en");
        let unknown: Vec<_> = found
            .iter()
            .filter(|(key, _)| {
                !key.contains('{') && !own.contains_key(key) && !shell.contains_key(key)
            })
            .collect();
        assert!(unknown.is_empty(), "chaves inexistentes: {unknown:?}");
    }
}
