//! O que alguém que envia para o mesmo repositório pode mandar.

use std::fs;

use super::Sandbox;
use super::status::{run, write};
use super::sync::{asked, pair, sync};
use crate::{GitError, Mode, Stop};

#[test]
fn a_repository_that_arrives_inside_the_vault_is_never_used() {
    let sandbox = Sandbox::new();
    let (_, a, b) = pair(&sandbox, &[("notas/n.md", "1\n")]);
    // `HEAD`, `objects` e `refs` bastam para o Git tomar a pasta por um
    // repositório, com a configuração que veio junto.
    let config = "[core]\n\trepositoryformatversion = 0\n\tbare = false\n\tworktree = .\n\
                  [filter \"x\"]\n\tclean = echo ruim > ../rodou\n";
    for (path, contents) in [
        ("HEAD", "ref: refs/heads/main\n"),
        ("objects/x", ""),
        ("refs/x", ""),
        ("config", config),
        (".gitattributes", "*.md filter=x\n"),
    ] {
        write(&b, &format!("notas/{path}"), contents.as_bytes());
    }
    sync(&b);
    sync(&a);

    write(&a, "notas/n.md", b"2\n");
    let found = sandbox.git(&a.root.join("notas")).locate();
    // Um repositório achado leria a configuração dele aqui.
    if let Ok(found) = &found {
        let _ = found.git.status();
    }

    assert!(!a.root.join("rodou").exists());
    let Err(GitError::Other { message, .. }) = found else {
        panic!("{found:?}");
    };
    assert!(message.contains("bare repository"), "{message}");
}

#[test]
fn a_link_in_the_folder_of_the_app_stops_the_sync() {
    let sandbox = Sandbox::new();
    let (_, a, b) = pair(
        &sandbox,
        &[(".scriba/favorites.json", "{}"), ("n.md", "1\n")],
    );
    fs::write(b.root.join("alvo"), "../../segredo.json").unwrap();
    let target = asked(&b, &["hash-object", "-w", "alvo"]);
    let before = asked(&a, &["rev-parse", "HEAD"]);
    let send = |path: &str| {
        let entry = format!("120000,{target},{path}");
        run(&b, &["update-index", "--add", "--cacheinfo", &entry]);
        run(&b, &["commit", "--quiet", "-m", "c"]);
        run(&b, &["push", "--quiet", "origin", "main"]);
    };

    for path in [".scriba/favorites.json", "sub/.SCRIBA/time"] {
        send(path);
        let stopped = a.sync(Mode::Asked, &mut |_| {});
        let Err(Stop::Error(GitError::Other { message, .. })) = stopped else {
            panic!("{path}: {stopped:?}");
        };
        assert!(message.contains(path), "{message}");
        assert_eq!(asked(&a, &["rev-parse", "HEAD"]), before);
        run(&b, &["rm", "--quiet", "--cached", path]);
        run(&b, &["commit", "--quiet", "-m", "c"]);
        run(&b, &["push", "--quiet", "origin", "main"]);
    }
    // Um link que é uma nota passa: o Scriba não segue o que sai do vault.
    send("atalho.md");
    a.sync(Mode::Asked, &mut |_| {}).unwrap();
}
