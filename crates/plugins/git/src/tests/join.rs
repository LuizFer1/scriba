//! O que na junção e no envio não pode virar pergunta, erro nem volta sem fim.

use std::fs;

use super::Sandbox;
use super::status::{commit, run, write};
use super::sync::{asked, configured, files, idle, kept, pair, server, sync, synced};
use crate::Git;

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

#[test]
fn a_hidden_file_in_conflict_under_a_new_name_keeps_this_side() {
    let sandbox = Sandbox::new();
    // Linhas próprias de cada um: senão o Git trocaria os pares.
    let text = |file: &str, first: &str| format!("{first}\n{file} 2\n{file} 3\n{file} 4\n");
    let (app, state, copy) = ("app", "state", "copy");
    let base = [text(app, "1"), text(state, "1"), text(copy, "1")];
    let (server, a, b) = pair(
        &sandbox,
        &[
            ("proj/n.md", "n\n"),
            ("proj/.obsidian/app.json", &base[0]),
            (".scriba/a.json", &base[1]),
            (".obsidian/c.json", &base[2]),
        ],
    );
    let moved = |git: &Git, from: &str, to: &str| {
        fs::rename(git.root.join(from), git.root.join(to)).unwrap();
    };
    // De a: a pasta e um arquivo mudam de nome, e o outro cada lado renomeia
    // de um jeito.
    moved(&a, "proj", "novo");
    moved(&a, ".scriba/a.json", ".scriba/b.json");
    moved(&a, ".obsidian/c.json", ".obsidian/dele.json");
    moved(&b, ".obsidian/c.json", ".obsidian/meu.json");
    for (git, first, folder, state_file, copy_file) in [
        (&a, "de a", "novo", ".scriba/b.json", ".obsidian/dele.json"),
        (&b, "de b", "proj", ".scriba/a.json", ".obsidian/meu.json"),
    ] {
        let folder = format!("{folder}/.obsidian");
        write(
            git,
            &format!("{folder}/app.json"),
            text(app, first).as_bytes(),
        );
        write(git, &format!("{folder}/novo.json"), first.as_bytes());
        write(git, state_file, text(state, first).as_bytes());
        write(git, copy_file, text(copy, first).as_bytes());
    }
    sync(&a);
    sync(&b);
    sync(&a);
    let here = [
        ("novo/.obsidian/app.json", text(app, "de b")),
        ("novo/.obsidian/novo.json", "de b".to_owned()),
        (".scriba/b.json", text(state, "de b")),
        (".obsidian/meu.json", text(copy, "de b")),
    ];
    for git in [&a, &b] {
        for (path, contents) in &here {
            let found = fs::read_to_string(git.root.join(path)).ok();
            assert_eq!(found.as_ref(), Some(contents), "{:?} {path}", git.root);
        }
        for gone in ["proj", ".scriba/a.json", ".obsidian/dele.json"] {
            assert!(!git.root.join(gone).exists(), "{:?} {gone}", git.root);
        }
    }
    idle(&server, &[&a, &b]);
}

#[test]
fn a_hidden_file_renamed_here_in_a_folder_renamed_there_has_no_marks() {
    let sandbox = Sandbox::new();
    let text = |file: &str, first: &str| format!("{first}\n{file} 2\n{file} 3\n{file} 4\n");
    let (app, state) = ("app", "state");
    let base = [text(app, "1"), text(state, "1")];
    let (server, a, b) = pair(
        &sandbox,
        &[
            ("proj/n.md", "n\n"),
            ("proj/.obsidian/c.json", &base[0]),
            ("proj/.scriba/types/s.json", &base[1]),
        ],
    );
    fs::rename(a.root.join("proj"), a.root.join("novo")).unwrap();
    for (git, first, folder, name) in [
        (&a, "de a", "novo", None),
        (&b, "de b", "proj", Some("meu")),
    ] {
        for (file, old) in [(app, ".obsidian/c.json"), (state, ".scriba/types/s.json")] {
            let old = git.root.join(folder).join(old);
            let new = name.map_or(old.clone(), |name| {
                old.with_file_name(format!("{name}.json"))
            });
            fs::remove_file(&old).unwrap();
            fs::write(new, text(file, first)).unwrap();
        }
    }
    sync(&a);
    sync(&b);
    sync(&a);
    for git in [&a, &b] {
        for (file, path) in [
            (app, ".obsidian/meu.json"),
            (state, ".scriba/types/meu.json"),
        ] {
            let found = fs::read_to_string(git.root.join("novo").join(path)).ok();
            assert_eq!(found, Some(text(file, "de b")), "{:?} {path}", git.root);
        }
    }
    idle(&server, &[&a, &b]);
}

#[test]
fn notes_of_a_vault_in_a_hidden_folder_are_still_joined() {
    let sandbox = Sandbox::new();
    let server = server(&sandbox);
    let prefix = ".casa/[v] ção/";
    let lines = |first: &str, last: &str| format!("{first}\n2\n3\n4\n5\n6\n{last}\n");
    let mut a = configured(sandbox.repository("a"), &server);
    a.prefix = prefix.to_owned();
    write(&a, &format!("{prefix}n.md"), lines("1", "7").as_bytes());
    write(
        &a,
        &format!("{prefix}.obsidian/c.json"),
        lines("1", "7").as_bytes(),
    );
    sync(&a);
    let mut b = sandbox.git(&sandbox.dir("b"));
    let clone = ["clone", "--quiet", server.root.to_str().unwrap(), "."];
    run(&b, &clone);
    b.prefix = prefix.to_owned();
    let b = configured(b, &server);
    for (git, contents) in [(&a, lines("um", "7")), (&b, lines("1", "sete"))] {
        for file in ["n.md", ".obsidian/c.json"] {
            write(git, &format!("{prefix}{file}"), contents.as_bytes());
        }
    }
    sync(&a);
    sync(&b);
    let read = |file: &str| fs::read_to_string(b.root.join(prefix).join(file)).unwrap();
    assert_eq!(read("n.md"), lines("um", "sete"));
    assert_eq!(read(".obsidian/c.json"), lines("1", "sete"));
    sync(&a);
    idle(&server, &[&a, &b]);
}

#[test]
fn what_only_the_other_side_advanced_is_not_counted_as_ahead() {
    let sandbox = Sandbox::new();
    let (_, a, b) = pair(&sandbox, &[("n.md", "1\n")]);
    write(&b, ".scriba/session.json", b"de b\n");
    // Outra ferramenta a guardou, e depois buscou o que há do outro lado.
    commit(&b);
    write(&a, "n.md", b"2\n");
    sync(&a);
    run(&b, &["fetch", "--quiet"]);
    let status = b.status().unwrap();
    assert_eq!((status.ahead, status.behind), (0, 1));
}
