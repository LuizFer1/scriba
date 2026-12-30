//! Os plugins da comunidade: o que `scriba plugin check` responde.

use scriba_plugin_community::check;

use super::*;

/// Um plugin não pode desenhar um bloco que já é do Scriba.
#[gpui_kit::test]
fn every_block_of_scriba_is_taken(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let mut settings = pt_br_settings();
    settings.plugins = ["mermaid", "draw"].map(|id| (id.to_owned(), true)).into();
    let (shell, cx) = testing::open(cx, scriba_app::init, settings, dir.path());
    shell.update(cx, |shell, cx| {
        let ours: Vec<_> = shell.block_exporters(cx).into_keys().collect();
        assert!(ours.len() >= 5, "{ours:?}");
        for language in ours {
            assert!((AROUND.block_taken)(language), "{language}");
        }
    });
    assert!(!(AROUND.block_taken)("leitura"));
    // Um bloco de código qualquer, já escrito nas notas, não vai para um plugin.
    for language in ["json", "bash", "yaml", "sql", "rust", "text"] {
        assert!((AROUND.block_taken)(language), "{language}");
    }
}

/// Uma letra sozinha deixaria de ser escrita, e o plugin saberia o que se
/// digita.
#[test]
fn a_plugin_takes_no_key_that_writes() {
    for keys in ["ctrl-alt-l", "alt-x", "f8", "shift-f5", "ctrl-k a"] {
        assert!((AROUND.keys_valid)(keys), "{keys}");
    }
    for keys in [
        "a",
        "shift-a",
        "space",
        "enter",
        "backspace",
        "a ctrl-k",
        "tab",
        "",
    ] {
        assert!(!(AROUND.keys_valid)(keys), "{keys}");
    }
}

#[gpui_kit::test]
fn a_check_says_what_is_wrong(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    testing::open(cx, scriba_app::init, pt_br_settings(), dir.path());
    let folder = tempfile::tempdir().unwrap();
    assert_eq!(
        check(folder.path()).unwrap_err(),
        "Falta o arquivo manifest.json."
    );
    let manifest = r#"{ "id": "x", "version": "1.0.0", "api": "1.0", "name": { "en": "X" },
        "summary": { "en": "X" }, "author": "x", "license": "MIT",
        "repository": "https://x.com", "contributes": { "blocks": ["query"] } }"#;
    std::fs::write(folder.path().join("manifest.json"), manifest).unwrap();
    let why = check(folder.path()).unwrap_err();
    assert_eq!(
        why,
        "O manifest.json tem erros:\n  id: não é válido\n  contributes.blocks[0]: já tem outro uso"
    );
}
