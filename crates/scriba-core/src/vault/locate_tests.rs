use std::fs;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use super::*;

fn dir_in(root: &TempDir, path: &str) -> PathBuf {
    let full = root.path().join(path);
    fs::create_dir_all(&full).unwrap();
    full
}

fn file_in(root: &TempDir, path: &str) -> PathBuf {
    let full = root.path().join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(&full, b"x").unwrap();
    full
}

fn assert_same_dir(found: &Path, expected: &Path) {
    assert_eq!(
        fs::canonicalize(found).unwrap(),
        fs::canonicalize(expected).unwrap()
    );
    assert!(!found.to_string_lossy().starts_with(r"\\?\"));
}

#[test]
fn known_vault_picks_the_longest_nested() {
    let root = TempDir::new().unwrap();
    let outer = dir_in(&root, "a");
    let inner = dir_in(&root, "a/b");
    let file = file_in(&root, "a/b/n.md");
    assert_eq!(
        known_vault(&file, &[outer, inner.clone()], false),
        Some(inner)
    );
}

#[test]
fn holds_compares_case_only_when_asked() {
    let vault = Path::new("C:/Vault");
    let file = Path::new("c:/vault/n.md");
    assert!(holds(vault, file, true));
    assert!(!holds(vault, file, false));
    assert!(holds(vault, Path::new("C:/Vault/n.md"), false));
}

#[test]
fn known_vault_resolves_dot_dot() {
    let root = TempDir::new().unwrap();
    let vault = dir_in(&root, "v");
    dir_in(&root, "other");
    file_in(&root, "other/n.md");
    let sneaky = root.path().join("other/../v/../other/n.md");
    assert_eq!(
        known_vault(&sneaky, std::slice::from_ref(&vault), false),
        None
    );
    file_in(&root, "v/m.md");
    let via = root.path().join("other/../v/m.md");
    assert_eq!(
        known_vault(&via, std::slice::from_ref(&vault), false),
        Some(vault)
    );
}

#[test]
fn known_vault_ignores_missing_recent_and_outsiders() {
    let root = TempDir::new().unwrap();
    let vault = dir_in(&root, "v");
    let gone = root.path().join("gone");
    let inside = file_in(&root, "v/n.md");
    assert_eq!(
        known_vault(&inside, &[gone.clone(), vault.clone()], false),
        Some(vault.clone())
    );
    let outside = file_in(&root, "out/n.md");
    assert_eq!(known_vault(&outside, &[gone, vault], false), None);
}

#[test]
fn marked_root_finds_scriba_two_levels_up() {
    let root = TempDir::new().unwrap();
    dir_in(&root, "v/.scriba");
    let file = file_in(&root, "v/a/b/n.md");
    let (found, marker) = marked_root(&file).unwrap();
    assert_eq!(marker, Marker::Scriba);
    assert_same_dir(&found, &root.path().join("v"));
}

#[test]
fn marked_root_prefers_the_closest_marker() {
    let root = TempDir::new().unwrap();
    dir_in(&root, "v/.scriba");
    dir_in(&root, "v/a/.obsidian");
    let file = file_in(&root, "v/a/b/n.md");
    let (found, marker) = marked_root(&file).unwrap();
    assert_eq!(marker, Marker::Obsidian);
    assert_same_dir(&found, &root.path().join("v/a"));
}

#[test]
fn marked_root_prefers_scriba_in_the_same_folder() {
    let root = TempDir::new().unwrap();
    dir_in(&root, "v/.scriba");
    dir_in(&root, "v/.obsidian");
    let file = file_in(&root, "v/n.md");
    assert_eq!(marked_root(&file).unwrap().1, Marker::Scriba);
}

#[test]
fn marked_root_is_none_without_marks() {
    let root = TempDir::new().unwrap();
    // Uma marca acima da pasta temporária do sistema (um vault na pasta do
    // usuário) tornaria o teste sem sentido: nesse caso ele não confere nada.
    if marked_root(root.path()).is_some() {
        return;
    }
    let file = file_in(&root, "a/n.md");
    assert_eq!(marked_root(&file), None);
}

#[test]
fn marked_root_is_none_for_a_missing_file() {
    let root = TempDir::new().unwrap();
    assert_eq!(marked_root(&root.path().join("falta/n.md")), None);
}

#[test]
fn without_verbatim_strips_only_drive_prefixes() {
    assert_eq!(
        without_verbatim(Path::new(r"\\?\C:\v")),
        PathBuf::from(r"C:\v")
    );
    let unc = Path::new(r"\\?\UNC\s\x");
    assert_eq!(without_verbatim(unc), unc);
    assert_eq!(without_verbatim(Path::new("/a/b")), PathBuf::from("/a/b"));
}
