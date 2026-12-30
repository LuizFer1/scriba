use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use scriba_community::records::package_file;
use scriba_community::{
    LoadError, Manifest, Origin, Package, Permission, Record, Records, Surroundings,
};
use serde_json::{Value, json};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

const AROUND: Surroundings = Surroundings {
    block_taken: |_| false,
    keys_valid: |_| true,
};

/// Um plugin em `place`, um `.zip` ou uma pasta; o WASM não importa aqui.
fn write(place: &Path, version: &str, permissions: &[&str]) -> Package {
    let manifest = json!({
        "id": "prova", "version": version, "api": "1.0", "name": { "en": "Proof" },
        "summary": { "en": "Proof" }, "author": "x", "license": "MIT",
        "repository": "https://x.com", "permissions": permissions,
        "contributes": { "options": [
            { "id": "ppm", "type": "number", "default": 220, "title": { "en": "Speed" } },
        ] },
    });
    let files = [
        ("manifest.json", manifest.to_string()),
        ("plugin.wasm", "x".to_owned()),
    ];
    if place.extension().is_some_and(|kind| kind == "zip") {
        std::fs::create_dir_all(place.parent().unwrap()).unwrap();
        let mut zip = ZipWriter::new(File::create(place).unwrap());
        for (name, content) in files {
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        return Package::from_zip(File::open(place).unwrap(), AROUND).unwrap();
    }
    std::fs::create_dir_all(place).unwrap();
    for (name, content) in files {
        std::fs::write(place.join(name), content).unwrap();
    }
    Package::from_folder(place, AROUND).unwrap()
}

fn installed(dir: &Path, origin: Origin) -> (PathBuf, Record) {
    let folder = match &origin {
        Origin::Catalog => package_file(dir, "prova", &"1.0.0".parse().unwrap()),
        Origin::Folder(folder) => folder.clone(),
    };
    let package = write(&folder, "1.0.0", &["notes:read"]);
    (folder, Record::accepted(&package.manifest, origin))
}

#[test]
fn records_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(Records::load(dir.path()), Records::default());
    let (_, record) = installed(dir.path(), Origin::Folder(dir.path().join("dev")));
    let mut records = Records {
        allowed: true,
        ..Records::default()
    };
    records.plugins.insert("prova".to_owned(), record);
    records.save(dir.path()).unwrap();
    assert_eq!(Records::load(dir.path()), records);
}

#[test]
fn a_broken_file_installs_nothing_and_is_kept_aside() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("community.json"), "{ \"allowed\": tru").unwrap();
    assert_eq!(Records::load(dir.path()), Records::default());
    let kept = std::fs::read_to_string(dir.path().join("community.json.bak")).unwrap();
    assert!(kept.contains("tru"));
}

#[test]
fn a_manifest_that_asks_for_more_does_not_load() {
    let dir = tempfile::tempdir().unwrap();
    for origin in [Origin::Catalog, Origin::Folder(dir.path().join("dev"))] {
        let (folder, record) = installed(dir.path(), origin);
        assert!(record.open("prova", dir.path(), AROUND).is_ok());
        write(&folder, "1.0.0", &["notes:read", "network:x.com"]);
        let Err(LoadError::Asks(more)) = record.open("prova", dir.path(), AROUND) else {
            panic!("carregou");
        };
        let more: Vec<_> = more.permissions.into_iter().collect();
        assert_eq!(more, [Permission::Network("x.com".to_owned())]);
        // Pedir menos não é problema.
        write(&folder, "1.0.0", &[]);
        assert!(record.open("prova", dir.path(), AROUND).is_ok());
    }
}

/// Alterar notas já inclui ler.
#[test]
fn who_accepted_writing_accepted_reading() {
    let dir = tempfile::tempdir().unwrap();
    let package = write(dir.path(), "1.0.0", &["notes:write"]);
    let record = Record::accepted(&package.manifest, Origin::Folder(dir.path().into()));
    write(dir.path(), "1.0.0", &["notes:write", "notes:read"]);
    assert!(record.open("prova", dir.path(), AROUND).is_ok());
}

#[test]
fn only_a_folder_changes_version_by_itself() {
    let dir = tempfile::tempdir().unwrap();
    let (folder, record) = installed(dir.path(), Origin::Catalog);
    write(&folder, "1.0.1", &["notes:read"]);
    let result = record.open("prova", dir.path(), AROUND);
    assert!(matches!(result, Err(LoadError::OtherVersion(_))));
    let (folder, record) = installed(dir.path(), Origin::Folder(dir.path().join("dev")));
    write(&folder, "1.0.1", &["notes:read"]);
    assert!(record.open("prova", dir.path(), AROUND).is_ok());
    let result = record.open("outro", dir.path(), AROUND);
    assert!(matches!(result, Err(LoadError::OtherPlugin(id)) if id == "prova"));
}

#[test]
fn an_option_that_no_longer_fits_goes_back_to_the_default() {
    let dir = tempfile::tempdir().unwrap();
    let package = write(dir.path(), "1.0.0", &[]);
    let mut record = Record::accepted(&package.manifest, Origin::Catalog);
    let ppm = |record: &Record| record.options(&package.manifest)["ppm"].clone();
    assert_eq!(ppm(&record), json!(220));
    record.options.insert("ppm".to_owned(), json!(300));
    record.options.insert("sumiu".to_owned(), Value::Null);
    assert_eq!(ppm(&record), json!(300));
    assert_eq!(record.options(&package.manifest).len(), 1);
    record.options.insert("ppm".to_owned(), json!("muito"));
    assert_eq!(ppm(&record), json!(220));
}

/// Com a internet, um bloco novo é mais um texto que pode sair daqui.
#[test]
fn a_new_block_with_the_internet_is_asked_about() {
    let dir = tempfile::tempdir().unwrap();
    let manifest = |permissions: &[&str], blocks: &[&str]| {
        let mut manifest = write(dir.path(), "1.0.0", permissions).manifest;
        manifest.contributes.blocks = blocks.iter().map(ToString::to_string).collect();
        manifest
    };
    let asks = |before: &Manifest, now: &Manifest| -> Vec<String> {
        let record = Record::accepted(before, Origin::Catalog);
        record.not_accepted(now).blocks.into_iter().collect()
    };
    let one = manifest(&["network:x.com"], &["um"]);
    let two = manifest(&["network:x.com"], &["um", "dois"]);
    assert_eq!(asks(&one, &two), ["dois"]);
    assert!(asks(&two, &one).is_empty());
    // Sem internet, ou para quem já lê as notas, não muda nada.
    assert!(asks(&manifest(&[], &["um"]), &manifest(&[], &["dois"])).is_empty());
    let reads = ["network:x.com", "notes:read"];
    assert!(asks(&manifest(&reads, &[]), &manifest(&reads, &["um"])).is_empty());
}
