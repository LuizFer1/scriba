use std::collections::BTreeSet;
use std::fs;
use std::time::{Duration, Instant};

use super::Sandbox;
use super::sync::pair;
use crate::status::parse;
use crate::{ChangeKind, Changed, Git, Limits, Status};

pub(super) fn write(git: &Git, path: &str, contents: &[u8]) {
    let file = git.root.join(path);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, contents).unwrap();
}

pub(super) fn run(git: &Git, args: &[&str]) {
    let who = ["-c", "user.name=a", "-c", "user.email=a@a"];
    git.run(who.iter().chain(args), Limits::SLOW).unwrap();
}

pub(super) fn commit(git: &Git) {
    run(git, &["add", "-A"]);
    run(git, &["commit", "--quiet", "-m", "c"]);
}

fn listed(changes: &[Changed]) -> Vec<(&str, ChangeKind)> {
    changes
        .iter()
        .map(|change| (change.path.as_str(), change.kind.clone()))
        .collect()
}

fn unsent(git: &Git) -> Vec<String> {
    let unsent = git.status().unwrap().unsent;
    unsent.iter().map(ToString::to_string).collect()
}

fn renamed(from: &str) -> ChangeKind {
    ChangeKind::Renamed {
        from: scriba_core::vault::VaultPath::new(from).unwrap(),
    }
}

#[test]
fn every_kind_of_change_is_told() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    for name in [
        "muda.md",
        "sai.md",
        "antiga.md",
        "solta.md",
        "igual.md",
        "repetida.md",
    ] {
        write(&git, name, format!("conteúdo de {name}\n").as_bytes());
    }
    commit(&git);
    write(&git, "muda.md", b"outra coisa\n");
    fs::remove_file(git.root.join("sai.md")).unwrap();
    run(&git, &["mv", "antiga.md", "nova.md"]);
    run(&git, &["mv", "repetida.md", "movida.md"]);
    write(&git, "repetida.md", b"outra com o mesmo nome\n");
    write(&git, "pasta/criada.md", b"x\n");
    run(&git, &["rm", "--quiet", "--cached", "solta.md"]);
    write(&git, "passou.md", b"x\n");
    run(&git, &["add", "passou.md"]);
    fs::remove_file(git.root.join("passou.md")).unwrap();
    write(&git, "anunciada.md", "só anunciada\n".as_bytes());
    run(&git, &["add", "-N", "anunciada.md"]);
    run(&git, &["rm", "--quiet", "--cached", "igual.md"]);
    run(&git, &["add", "-N", "igual.md"]);

    let status = git.status().unwrap();
    assert_eq!(status.branch.as_deref(), Some("main"));
    // Sem endereço, o que já foi guardado não falta enviar.
    assert_eq!((status.remote, status.unsent), (None, BTreeSet::new()));
    assert_eq!(
        listed(&status.changes),
        [
            ("anunciada.md", ChangeKind::New),
            ("igual.md", ChangeKind::Edited),
            ("movida.md", ChangeKind::New),
            ("muda.md", ChangeKind::Edited),
            ("nova.md", renamed("antiga.md")),
            ("pasta/criada.md", ChangeKind::New),
            ("repetida.md", ChangeKind::Edited),
            ("sai.md", ChangeKind::Deleted),
            ("solta.md", ChangeKind::Edited),
        ]
    );
}

#[test]
fn a_copy_is_new_and_another_repository_is_not_a_note() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    run(&git, &["config", "diff.renames", "copies"]);
    run(&git, &["config", "status.renames", "copies"]);
    let text: String = (1..30).map(|n| format!("{n}\n")).collect();
    write(&git, "base.md", text.as_bytes());
    commit(&git);
    write(&git, "copia.md", text.as_bytes());
    write(&git, "base.md", format!("{text}mais\n").as_bytes());
    run(&git, &["add", "-A"]);
    let inner = sandbox.repository("repo/sub");
    write(&inner, "n.md", b"a\n");
    let expected = [
        ("base.md", ChangeKind::Edited),
        ("copia.md", ChangeKind::New),
    ];
    assert_eq!(listed(&git.status().unwrap().changes), expected);
    // Rastreado por um `add -A`, vira submódulo.
    commit(&inner);
    run(&git, &["add", "-A"]);
    write(&inner, "n.md", b"b\n");
    assert_eq!(listed(&git.status().unwrap().changes), expected);
}

#[test]
fn a_repository_without_commits_has_everything_new() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    write(&git, "solta.md", b"a\n");
    write(&git, "preparada.md", b"b\n");
    run(&git, &["add", "preparada.md"]);
    let status = git.status().unwrap();
    assert_eq!(status.branch.as_deref(), Some("main"));
    assert_eq!(
        listed(&status.changes),
        [
            ("preparada.md", ChangeKind::New),
            ("solta.md", ChangeKind::New)
        ]
    );
}

#[test]
fn names_survive_the_output_of_the_status() {
    let zeros = "0".repeat(40);
    let entry = format!("N... 100644 100644 100644 {zeros} {zeros}");
    let output = format!(
        "# branch.oid {zeros}\0# branch.head (detached)\0# branch.upstream o/main\0\
         # branch.ab +2 -13\0\
         1 .M {entry} v/com espaço \"e aspas\"\nem duas.md\0\
         2 R. {entry} R100 v/para cá.md\0v/de\nlá.md\0\
         u UU N... 100644 100644 100644 100644 {zeros} {zeros} {zeros} v/em conflito.md\0\
         2 RD {entry} R100 v/sumiu.md\0v/nome antigo.md\0\
         ? v/.scriba/config.json\0? fora.md\0"
    );
    let (status, upstream, ahead) = parse(output.as_bytes(), "v/");
    assert_eq!(upstream.as_deref(), Some("o/main"));
    assert_eq!(ahead, Some(2));
    assert_eq!(status.branch, None);
    assert_eq!(
        listed(&status.changes),
        [
            (".scriba/config.json", ChangeKind::New),
            ("com espaço \"e aspas\"\nem duas.md", ChangeKind::Edited),
            ("em conflito.md", ChangeKind::Edited),
            ("nome antigo.md", ChangeKind::Deleted),
            ("para cá.md", renamed("de\nlá.md")),
        ]
    );
    let settings: Vec<_> = status.changes.iter().map(Changed::is_settings).collect();
    assert_eq!(settings, [true, false, false, false, false]);
}

#[test]
fn real_names_are_read_as_they_are() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    let mut names = vec!["Lançamento e ação.md", "d'água [1].md"];
    if cfg!(unix) {
        names.extend(["aspas \"duplas\".md", "duas\nlinhas.md", "a*.md"]);
    }
    names.sort_unstable();
    for name in &names {
        write(&git, name, b"a\n");
    }
    commit(&git);
    for name in &names {
        write(&git, name, b"b\n");
    }
    let status = git.status().unwrap();
    let found: Vec<_> = status.changes.iter().map(|c| c.path.as_str()).collect();
    assert_eq!(found, names);
}

#[test]
fn the_state_of_this_computer_is_left_out() {
    let state = [
        ".scriba/session.json",
        ".scriba/graph/g.json",
        ".scriba/time/running",
        ".scriba/config.json.1.tmp",
        ".scriba/time/2026-12.md.bak",
        ".scriba-1-2.tmp",
        "sub/.scriba-3.tmp",
    ];
    let sandbox = Sandbox::new();
    for (repository, inside) in [("raiz", ""), ("maior", "Meu [vault] x/")] {
        let mut git = sandbox.repository(repository);
        let at = |path: &str| format!("{inside}{path}");
        write(&git, &at(".scriba/config.json"), b"{}");
        for path in state {
            write(&git, &at(path), b"1");
        }
        git.prefix = inside.to_owned();
        // Sem rastrear, só a configuração aparece.
        let status = git.status().unwrap();
        assert_eq!(
            listed(&status.changes),
            [(".scriba/config.json", ChangeKind::New)],
            "{inside}"
        );
        // Rastreados por alguém e mudados, continuam fora.
        commit(&git);
        write(&git, &at(".scriba/config.json"), b"{ }");
        for path in state {
            write(&git, &at(path), b"2");
        }
        let status = git.status().unwrap();
        assert_eq!(
            listed(&status.changes),
            [(".scriba/config.json", ChangeKind::Edited)],
            "{inside}"
        );
    }
}

#[test]
fn a_folder_with_pattern_characters_is_taken_literally() {
    let sandbox = Sandbox::new();
    let mut git = sandbox.repository("repo");
    // O Windows não aceita `*` num nome.
    let vault = if cfg!(windows) { "n [x]" } else { "n [x]*" };
    write(&git, &format!("{vault}/dentro.md"), b"a\n");
    for outside in ["n x", "n [x] 2"] {
        write(&git, &format!("{outside}/fora.md"), b"a\n");
    }
    git.prefix = format!("{vault}/");
    let status = git.status().unwrap();
    assert_eq!(listed(&status.changes), [("dentro.md", ChangeKind::New)]);
}

#[test]
fn what_is_left_to_send_and_the_address_are_read() {
    let sandbox = Sandbox::new();
    let server = sandbox.repository("servidor");
    write(&server, "n.md", b"a\n");
    commit(&server);
    let git = sandbox.git(&sandbox.dir("copia"));
    let address = server.root.to_str().unwrap();
    run(&git, &["clone", "--quiet", address, "."]);
    write(&server, "n.md", b"b\n");
    commit(&server);
    write(&git, "outra.md", b"a\n");
    commit(&git);
    run(&git, &["fetch", "--quiet"]);
    let status = git.status().unwrap();
    assert_eq!(unsent(&git), ["outra.md"]);
    assert!(status.changes.is_empty());
    assert!(status.remote.unwrap().ends_with("servidor"));

    let secret = "https://ana:segredo@exemplo.org/n.git";
    run(&git, &["remote", "set-url", "origin", secret]);
    let remote = git.status().unwrap().remote.unwrap();
    assert_eq!(remote, "https://…@exemplo.org/n.git");
}

#[test]
fn ten_thousand_notes_are_read_in_under_a_second() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    for folder in 0..100 {
        for note in 0..100 {
            write(&git, &format!("{folder}/{note}.md"), b"nota\n");
        }
    }
    // O melhor de três: os outros testes rodam ao mesmo tempo.
    let timed = || -> (Status, Duration) {
        let once = |_| {
            let started = Instant::now();
            (git.status().unwrap(), started.elapsed())
        };
        (0..3).map(once).min_by_key(|(_, took)| *took).unwrap()
    };
    let (status, untracked) = timed();
    assert_eq!(status.changes.len(), 10_000);
    commit(&git);
    write(&git, "0/0.md", b"outra\n");
    let (status, committed) = timed();
    assert_eq!(status.changes.len(), 1);
    println!("sem commit: {untracked:?}; com commit: {committed:?}");
    assert!(untracked < Duration::from_secs(1), "{untracked:?}");
    assert!(committed < Duration::from_secs(1), "{committed:?}");
}

#[test]
fn without_a_branch_there_every_note_is_to_be_sent() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    run(
        &git,
        &["remote", "add", "origin", "git@exemplo.org:notas.git"],
    );
    assert!(unsent(&git).is_empty());
    write(&git, "a.md", b"um\n");
    commit(&git);
    assert_eq!(unsent(&git), ["a.md"]);
    // Configurado, sem nunca ter chegado nada de lá.
    run(&git, &["config", "branch.main.remote", "origin"]);
    run(&git, &["config", "branch.main.merge", "refs/heads/main"]);
    assert_eq!(unsent(&git), ["a.md"]);
}

#[test]
fn a_branch_there_that_is_not_followed_is_compared_too() {
    let sandbox = Sandbox::new();
    let server = sandbox.repository("servidor");
    run(&server, &["config", "core.bare", "true"]);
    let git = sandbox.repository("repo");
    let address = server.root.to_str().unwrap();
    run(&git, &["remote", "add", "origin", address]);
    for text in ["um\n", "dois\n"] {
        write(&git, "a.md", text.as_bytes());
        commit(&git);
    }
    run(&git, &["push", "--quiet", "origin", "main"]);
    assert!(unsent(&git).is_empty());
    // Só o estado deste computador: nada a enviar.
    write(&git, ".scriba/session.json", b"{}");
    commit(&git);
    assert!(unsent(&git).is_empty());
    // Buscado e não enviado: o que só está lá não conta.
    run(&git, &["push", "--quiet", "origin", "main"]);
    run(&git, &["reset", "--quiet", "--hard", "HEAD~1"]);
    write(&git, "a.md", "três\n".as_bytes());
    commit(&git);
    assert_eq!(unsent(&git), ["a.md"]);
    run(&git, &["checkout", "--quiet", "--detach"]);
    assert!(unsent(&git).is_empty());
}

#[test]
fn a_note_saved_twice_and_renamed_is_sent_once() {
    let sandbox = Sandbox::new();
    let (_, git, _) = pair(&sandbox, &[("a.md", "um\ndois\ntrês\n"), ("b.md", "b\n")]);
    run(&git, &["mv", "a.md", "nova.md"]);
    commit(&git);
    write(&git, "nova.md", "um\ndois\ntrês\nquatro\n".as_bytes());
    commit(&git);
    assert_eq!(unsent(&git), ["nova.md"]);
}
