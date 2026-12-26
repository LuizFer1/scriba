//! As tabelas de textos e os fontes, lidos pelo caminho: vale para qualquer
//! crate da lista, sem depender do que o binário embute.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Crates cujos textos e fontes são conferidos.
const CRATES: &[&str] = &[
    "scriba-app",
    "scriba-shell",
    "plugins/notes",
    "plugins/bases",
];

fn crate_dirs() -> impl Iterator<Item = PathBuf> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    CRATES.iter().map(move |name| crates.join(name))
}

fn table(lang: &str) -> BTreeMap<String, String> {
    let mut table = BTreeMap::new();
    for dir in crate_dirs() {
        // Nem todo crate da lista tem textos próprios.
        if !dir.join("locales").is_dir() {
            continue;
        }
        let path = dir.join("locales").join(format!("{lang}.json"));
        let source = std::fs::read_to_string(&path).unwrap();
        let texts: BTreeMap<String, String> = serde_json::from_str(&source).unwrap();
        table.extend(texts);
    }
    table
}

fn keys(lang: &str) -> BTreeSet<String> {
    table(lang).into_keys().collect()
}

fn placeholders(text: &str) -> BTreeSet<String> {
    text.split('{')
        .skip(1)
        .filter_map(|part| part.split_once('}').map(|(name, _)| name.to_owned()))
        .collect()
}

#[test]
fn both_languages_have_the_same_keys() {
    let missing_en: Vec<_> = keys("pt-BR").difference(&keys("en")).cloned().collect();
    let missing_pt: Vec<_> = keys("en").difference(&keys("pt-BR")).cloned().collect();
    assert!(missing_en.is_empty(), "faltam em en: {missing_en:?}");
    assert!(missing_pt.is_empty(), "faltam em pt-BR: {missing_pt:?}");
    assert!(!keys("en").is_empty());
}

#[test]
fn no_text_is_empty_and_placeholders_match() {
    let portuguese = table("pt-BR");
    for (key, text) in &table("en") {
        let other = &portuguese[key];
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
    for dir in crate_dirs() {
        visit(&dir.join("src"), &mut found);
    }
    // Uma chave montada com `format!` (`area.{area}`) não é literal.
    let english = table("en");
    let unknown: Vec<_> = found
        .iter()
        .filter(|(key, _)| !key.contains('{') && !english.contains_key(key))
        .collect();
    assert!(unknown.is_empty(), "chaves inexistentes: {unknown:?}");
}
