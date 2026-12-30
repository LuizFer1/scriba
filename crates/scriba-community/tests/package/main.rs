//! O pacote: o que se aceita, e o que se diz de cada erro.

use std::io::{Cursor, Write};

use scriba_community::{Package, PackageError, Permission, Problem, Surroundings, What};
use serde_json::{Value, json};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const AROUND: Surroundings = Surroundings {
    block_taken: |language| language == "mermaid",
    keys_valid: |keys| keys.starts_with("ctrl-"),
};

/// Só o bastante para o motor aceitar; a resposta é `{}`.
const EMPTY: &str = r#"(module
    (memory (export "memory") 1)
    (data (i32.const 65000) "{}")
    (func (export "scriba_alloc") (param i32) (result i32) i32.const 0)
    (func (export "scriba_call") (param i32 i32) (result i64) i64.const 0xfde800000002))"#;

fn manifest() -> Value {
    json!({
        "id": "contador-de-leitura",
        "version": "1.2.0",
        "api": "1.0",
        "name": { "pt-BR": "Contador", "en": "Counter" },
        "summary": { "en": "Reading time in a block" },
        "author": "fulano",
        "license": "MIT",
        "repository": "https://github.com/fulano/contador",
        "icon": "book-open-check",
        "permissions": ["notes:read", "network:api.exemplo.com"],
        "contributes": {
            "blocks": ["leitura"],
            "commands": [{ "id": "count", "title": { "en": "Count" }, "keys": "ctrl-alt-l" }],
            "panels": [{ "id": "words", "title": { "en": "Words" }, "place": "right" }],
            "options": [
                { "id": "ppm", "type": "number", "default": 220, "title": { "en": "Speed" } },
                { "id": "unit", "type": "choice", "default": "min", "title": { "en": "Unit" },
                  "choices": [{ "value": "min", "title": { "en": "Minutes" } }] },
            ],
        },
    })
}

fn zipped(files: &[(&str, &[u8])]) -> Cursor<Vec<u8>> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(content).unwrap();
    }
    zip.finish().unwrap()
}

fn read(manifest: &Value) -> Result<Package, PackageError> {
    let manifest = manifest.to_string();
    let files = [
        ("manifest.json", manifest.as_bytes()),
        ("plugin.wasm", b"x"),
    ];
    Package::from_zip(zipped(&files), AROUND)
}

/// Os erros do manifesto certo com `change` feito nele.
fn problems(change: impl FnOnce(&mut Value)) -> Vec<(String, What)> {
    let mut manifest = manifest();
    change(&mut manifest);
    match read(&manifest) {
        Err(PackageError::Problems(problems)) => problems
            .into_iter()
            .map(|Problem { at, what }| (at, what))
            .collect(),
        Ok(_) => Vec::new(),
        Err(other) => panic!("{other:?}"),
    }
}

#[track_caller]
fn one(change: impl FnOnce(&mut Value), at: &str, what: What) {
    assert_eq!(problems(change), [(at.to_owned(), what)]);
}

#[test]
fn a_folder_and_a_zip_give_the_same_package() {
    let folder = tempfile::tempdir().unwrap();
    let wasm = wat::parse_str(EMPTY).unwrap();
    let text = manifest().to_string();
    let files: [(&str, &[u8]); 3] = [
        ("manifest.json", text.as_bytes()),
        ("plugin.wasm", &wasm),
        ("README.md", "# Olá".as_bytes()),
    ];
    for (name, content) in files {
        std::fs::write(folder.path().join(name), content).unwrap();
    }
    for package in [
        Package::from_folder(folder.path(), AROUND).unwrap(),
        Package::from_zip(zipped(&files), AROUND).unwrap(),
    ] {
        assert_eq!(package.manifest.id, "contador-de-leitura");
        assert_eq!(package.manifest.name.get("pt-BR"), "Contador");
        assert_eq!(
            package.manifest.summary.get("pt-BR"),
            "Reading time in a block"
        );
        assert_eq!(package.readme.as_deref(), Some("# Olá"));
        assert!(
            package
                .manifest
                .permissions
                .contains(&Permission::ReadNotes)
        );
        package.try_out().unwrap();
    }
}

#[test]
fn a_missing_file_is_named() {
    let missing = |files: &[(&str, &[u8])]| match Package::from_zip(zipped(files), AROUND) {
        Err(PackageError::Missing(name)) => name,
        other => panic!("{other:?}"),
    };
    assert_eq!(missing(&[("plugin.wasm", b"x")]), "manifest.json");
    let text = manifest().to_string();
    assert_eq!(
        missing(&[("manifest.json", text.as_bytes())]),
        "plugin.wasm"
    );
    // Só vale na raiz, e com o nome exato.
    let deep = [
        ("../manifest.json", text.as_bytes()),
        ("a/manifest.json", b"x"),
    ];
    assert_eq!(missing(&deep), "manifest.json");
}

/// Dez mil vezes menor no `.zip` do que aberto.
#[test]
fn a_file_that_grows_too_much_is_refused() {
    let large = vec![0; (10 << 20) + 1];
    let text = manifest().to_string();
    let files = [
        ("manifest.json", text.as_bytes()),
        ("plugin.wasm", &large[..]),
    ];
    let result = Package::from_zip(zipped(&files), AROUND);
    assert!(matches!(result, Err(PackageError::TooLarge("plugin.wasm"))));
}

#[test]
fn a_wasm_that_does_not_run_is_told() {
    let package = read(&manifest()).unwrap();
    assert!(matches!(package.try_out(), Err(PackageError::Unfit(_))));
}

/// Antes de qualquer outro erro: o resto pode ser novidade de lá.
#[test]
fn a_newer_api_is_told_first() {
    for api in ["1.1", "2.0", "0.9", "1", "x"] {
        let mut manifest = manifest();
        manifest["api"] = json!(api);
        manifest["permissions"] = json!(["sonhos:ler"]);
        assert!(matches!(read(&manifest), Err(PackageError::Api(asked)) if asked == api));
    }
}

#[test]
fn an_unknown_field_is_ignored() {
    assert_eq!(problems(|m| m["mood"] = json!("calmo")), []);
}

#[test]
fn an_id_is_short_and_plain() {
    let long = "a".repeat(41);
    for id in [
        "ab",
        "Contador",
        "conta dor",
        "../x",
        "-abc",
        "abc-",
        "ação",
        &long,
    ] {
        one(|m| m["id"] = json!(id), "id", What::Invalid);
    }
}

#[test]
fn texts_need_english_and_nothing_hidden() {
    one(
        |m| m["name"] = json!({ "pt-BR": "x" }),
        "name.en",
        What::Missing,
    );
    one(|m| m["name"]["en"] = json!(" "), "name.en", What::Missing);
    one(
        |m| m["name"]["en"] = json!("x".repeat(61)),
        "name.en",
        What::TooLong,
    );
    for hidden in ["a\nb", "a\u{202e}b", "a\u{200b}b"] {
        one(
            |m| m["name"]["en"] = json!(hidden),
            "name.en",
            What::Invalid,
        );
    }
    one(
        |m| m["repository"] = json!("https://x.com@mal.example/a"),
        "repository",
        What::Invalid,
    );
}

#[test]
fn a_block_of_scriba_is_taken() {
    let at = "contributes.blocks[0]";
    one(
        |m| m["contributes"]["blocks"][0] = json!("mermaid"),
        at,
        What::Taken,
    );
    // Saber de uma nota gravada é saber o nome dela.
    one(
        |m| {
            m["permissions"] = json!([]);
            m["contributes"]["saved"] = json!(true);
        },
        "permissions.notes:read",
        What::Missing,
    );
    let twice = json!(["a1", "a1"]);
    one(
        |m| m["contributes"]["blocks"] = twice,
        "contributes.blocks[1]",
        What::Repeated,
    );
}

#[test]
fn a_command_and_a_panel_do_not_share_an_id() {
    let panel = "contributes.panels[0]";
    one(
        |m| m["contributes"]["panels"][0]["id"] = json!("count"),
        panel,
        What::Repeated,
    );
    let keys = "contributes.commands[0].keys";
    one(
        |m| m["contributes"]["commands"][0]["keys"] = json!("??"),
        keys,
        What::Invalid,
    );
}

#[test]
fn a_default_has_to_fit_the_option() {
    for (index, value) in [(0, json!("220")), (1, json!("hora"))] {
        let at = format!("contributes.options[{index}].default");
        one(
            |m| m["contributes"]["options"][index]["default"] = value,
            &at,
            What::Invalid,
        );
    }
}

#[test]
fn permissions_are_a_closed_list_of_public_names() {
    let accepts = |permission: &str| permission.parse::<Permission>().is_ok();
    for good in [
        "notes:read",
        "notes:write",
        "network:api.exemplo.com",
        "network:x1.io",
    ] {
        assert!(accepts(good), "{good}");
        assert_eq!(good.parse::<Permission>().unwrap().to_string(), good);
    }
    for bad in [
        "notes",
        "notes:all",
        "files:read",
        "network:",
        "network:*",
        "network:*.exemplo.com",
        "network:localhost",
        "network:roteador",
        "network:nas.local",
        "network:192.168.0.1",
        "network:exemplo.com:8080",
        "network:exemplo.com/x",
        "network:Exemplo.com",
        "network:exemplo.com.",
        "network:a@exemplo.com",
        "network:[::1]",
        "network:maçã.com",
        "network:0x7f.1",
    ] {
        assert!(!accepts(bad), "{bad}");
    }
    let mut manifest = manifest();
    manifest["permissions"] = json!(["files:read"]);
    let error = read(&manifest).unwrap_err();
    assert!(matches!(error, PackageError::Manifest(why) if why.contains("files:read")));
}
