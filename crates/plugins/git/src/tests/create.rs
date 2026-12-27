use std::fs;

use super::Sandbox;
use super::status::write;
use crate::{Git, GitError, Identity, Language, Limits, create, has_repository};

fn asked(git: &Git, args: &[&str]) -> String {
    let output = git.run(args, Limits::READ).unwrap();
    String::from_utf8(output.stdout).unwrap()
}

/// Um vault com uma nota e o estado deste computador, ainda sem repositório.
fn vault(sandbox: &Sandbox) -> Git {
    let git = sandbox.git(&sandbox.dir("vault"));
    write(&git, "n.md", b"a\n");
    write(&git, ".scriba/config.json", b"{}");
    write(&git, ".scriba/session.json", b"{}");
    git
}

#[test]
fn a_new_repository_keeps_line_endings_and_starts_with_the_vault() {
    let sandbox = Sandbox::new();
    let identity = "[user]\n\tname = Ana\n\temail = ana@exemplo.org\n";
    fs::write(sandbox.0.path().join("gitconfig"), identity).unwrap();
    let git = vault(&sandbox);
    git.init().unwrap();
    assert_eq!(asked(&git, &["symbolic-ref", "HEAD"]), "refs/heads/main\n");
    let autocrlf = ["config", "--local", "core.autocrlf"];
    assert_eq!(asked(&git, &autocrlf), "false\n");
    let kept = asked(&git, &["ls-tree", "-r", "--name-only", "HEAD"]);
    assert_eq!(kept, ".scriba/config.json\nn.md\n");
    assert_eq!(asked(&git, &["log", "--format=%s"]), "Scriba: n\n");
    // Já é um repositório: não ganha outro.
    assert!(matches!(git.init(), Err(GitError::Other { .. })));
}

#[test]
fn without_a_signer_the_repository_waits_for_the_first_commit() {
    let sandbox = Sandbox::new();
    let git = vault(&sandbox);
    assert_eq!(git.init(), Err(GitError::Identity));
    assert!(has_repository(&git.root));
    assert_eq!(git.identity(), Ok(None));
    // Um valor começado por `-` não vira opção.
    git.set_identity("-Ana", "ana@exemplo.org").unwrap();
    let expected = Identity {
        name: "-Ana".to_owned(),
        email: "ana@exemplo.org".to_owned(),
    };
    assert_eq!(git.identity(), Ok(Some(expected)));
    assert_eq!(git.save().map(|saved| saved.len()), Ok(2));
}

#[test]
fn an_empty_folder_becomes_a_repository() {
    let sandbox = Sandbox::new();
    let folder = sandbox.dir("vazio");
    let git = create(&folder, Language::English).unwrap();
    assert!(has_repository(&folder));
    assert_eq!(git.language, Language::English);
    // Nem a pasta nem uma dentro dela ganham outro repositório.
    for vault in [folder.clone(), sandbox.dir("vazio/notas")] {
        let refused = create(&vault, Language::English);
        assert!(matches!(refused, Err(GitError::Other { .. })), "{vault:?}");
    }
    assert!(!folder.join("notas/.git").exists());
}

#[test]
fn a_refused_address_says_why() {
    let why = |url| crate::create::refusal(url);
    assert_eq!(
        why("https://…@exemplo.org/n.git"),
        Some("git.ask.address.masked")
    );
    assert_eq!(why("http://exemplo.org/n.git"), Some("git.warn.address"));
}

#[test]
fn a_new_address_also_takes_the_pushes() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    git.set_remote("https://exemplo.org/n.git").unwrap();
    let push = "https://exemplo.org/envio.git";
    asked(&git, &["config", "remote.origin.pushurl", push]);
    git.set_remote("https://exemplo.org/outro.git").unwrap();
    let pushed = asked(&git, &["remote", "get-url", "--push", "origin"]);
    assert_eq!(pushed.trim_end(), "https://exemplo.org/outro.git");
}

#[test]
fn only_addresses_that_run_nothing_are_accepted() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    let folder = sandbox.dir("servidor");
    for bad in [
        "ext::sh -c calc",
        "--upload-pack=calc",
        "-oProxyCommand=calc",
        "http://exemplo.org/n.git",
        "file:///tmp/n.git",
        "exemplo.org:n.git",
        "relativa/n.git",
        "https://…@exemplo.org/n.git",
        "",
    ] {
        assert_eq!(git.set_remote(bad), Err(GitError::Address), "{bad}");
    }
    assert_eq!(asked(&git, &["remote"]), "");
    for good in [
        "https://exemplo.org/n.git",
        "ssh://git@exemplo.org/n.git",
        "git@exemplo.org:notas.git",
        folder.to_str().unwrap(),
    ] {
        git.set_remote(&format!(" {good} ")).unwrap();
        let url = asked(&git, &["config", "remote.origin.url"]);
        assert_eq!(url.trim_end(), good);
    }
}
