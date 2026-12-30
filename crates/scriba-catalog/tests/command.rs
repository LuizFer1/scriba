//! A ferramenta como o CI a chama.

use std::path::Path;
use std::process::{Command, Output};

use scriba_core::update::sign::SecretKey;

fn run(args: &[&str], secret: Option<&SecretKey>, dir: &Path) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_scriba-catalog"));
    command.args(args).current_dir(dir);
    command.env_remove("SCRIBA_CATALOG_KEY");
    if let Some(secret) = secret {
        command.env("SCRIBA_CATALOG_KEY", secret.to_hex());
    }
    command.output().unwrap()
}

#[test]
fn an_empty_catalog_is_signed_and_the_next_plugin_is_told() {
    let dir = tempfile::tempdir().unwrap();
    let (dir, secret) = (dir.path(), SecretKey::from_seed([9; 32]));
    std::fs::create_dir_all(dir.join("plugins")).unwrap();
    std::fs::create_dir(dir.join("out")).unwrap();
    std::fs::write(dir.join("blocked.json"), "[]").unwrap();
    std::fs::write(dir.join("key.txt"), secret.public().to_hex()).unwrap();
    let ok = |args: &[&str], secret: Option<&SecretKey>| {
        let output = run(args, secret, dir);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    ok(&["index", "--repo", ".", "--out", "out"], None);
    ok(&["sign", "--out", "out", "--key", "key.txt"], Some(&secret));
    // O rascunho não vai junto com o que se publica.
    let files: Vec<_> = std::fs::read_dir(dir.join("out")).unwrap().collect();
    assert_eq!(files.len(), 1);

    let commit = "1".repeat(40);
    let listing =
        format!(r#"{{"repository":"https://github.com/a/b","commit":"{commit}","folder":"x/y"}}"#);
    std::fs::write(dir.join("plugins/prova.json"), listing).unwrap();
    let published = ["--published", "out/index.signed", "--key", "key.txt"];
    let told = ok(&[&["next", "--repo", "."], &published[..]].concat(), None);
    let expected = format!(
        "id=prova\nrepository=https://github.com/a/b\ncommit={commit}\nfolder=x/y\n\
         review=https://github.com/a/b/tree/{commit}/x/y\npermissions=\nmore=false\n"
    );
    assert_eq!(told, expected);
}

#[test]
fn nothing_is_signed_without_the_right_key() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let draft = r#"{"number":1,"plugins":[],"blocked":[]}"#;
    std::fs::write(dir.join("draft.json"), draft).unwrap();
    let right = SecretKey::from_seed([9; 32]);
    std::fs::write(dir.join("key.txt"), right.public().to_hex()).unwrap();
    let args = ["sign", "--out", ".", "--key", "key.txt"];
    for secret in [None, Some(&SecretKey::from_seed([1; 32]))] {
        assert!(!run(&args, secret, dir).status.success());
        assert!(!dir.join("index.signed").exists());
    }
    assert!(run(&args, Some(&right), dir).status.success());
    // Um argumento errado não passa por outro.
    for args in [
        &["sign", "--saida", "."][..],
        &["publish"],
        &["next", "--repo"],
    ] {
        assert!(!run(args, Some(&right), dir).status.success(), "{args:?}");
    }
}
