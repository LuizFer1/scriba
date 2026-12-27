//! O que na junção e no envio não pode virar pergunta, erro nem volta sem fim.

use std::fs;

use super::Sandbox;
use super::status::{commit, run, write};
use super::sync::{asked, configured, files, idle, kept, pair, server, sync, synced};

#[test]
fn a_note_created_in_a_renamed_folder_follows_it() {
    let sandbox = Sandbox::new();
    let (server, a, b) = pair(&sandbox, &[("x/n.md", "1\n2\n3\n")]);
    fs::rename(a.root.join("x"), a.root.join("y")).unwrap();
    write(&b, "x/nova.md", b"b\n");
    sync(&a);
    sync(&b);
    sync(&a);
    for git in [&a, &b] {
        assert!(git.root.join("y/nova.md").exists(), "{:?}", git.root);
        assert!(!git.root.join("x/nova.md").exists(), "{:?}", git.root);
    }
    idle(&server, &[&a, &b]);
}

#[test]
fn the_state_of_another_vault_in_the_repository_never_stops_the_merge() {
    let sandbox = Sandbox::new();
    let server = server(&sandbox);
    let state = "outro/.scriba/session.json";
    let mut a = configured(sandbox.repository("a"), &server);
    write(&a, "notas/n.md", b"1\n");
    write(&a, state, b"base\n");
    commit(&a);
    a.prefix = "notas/".to_owned();
    sync(&a);
    let mut b = sandbox.git(&sandbox.dir("b"));
    run(
        &b,
        &["clone", "--quiet", server.root.to_str().unwrap(), "."],
    );
    b.prefix = "notas/".to_owned();
    let b = configured(b, &server);

    write(&a, state, b"de a\n");
    write(&a, "notas/de a.md", b"a\n");
    commit(&a);
    sync(&a);
    write(&b, state, b"de b\n");
    commit(&b);
    assert_eq!(sync(&b).received, files(&["de a.md"]));
    assert_eq!(kept(&b, state), "de b");
    idle(&server, &[&a, &b]);
}

#[test]
fn a_repository_inside_the_vault_is_left_out() {
    let sandbox = Sandbox::new();
    let (server, a, _) = pair(&sandbox, &[("n.md", "1\n")]);
    // Um ainda sem nenhum commit e outro com um.
    sandbox.repository("a/[vazio] ainda");
    let full = sandbox.repository("a/pasta/cheio");
    write(&full, "dentro.md", b"x\n");
    commit(&full);

    write(&a, "n.md", b"2\n");
    let note = ["n.md"];
    assert_eq!(sync(&a), synced(&note, &[], &note));
    let tree = ["ls-tree", "-r", "--name-only", "HEAD"];
    assert_eq!(asked(&server, &tree), "n.md");
    idle(&server, &[&a]);
}
