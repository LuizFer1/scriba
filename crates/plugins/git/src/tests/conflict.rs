//! O que vira pergunta, o que cada resposta deixa no disco, e que nenhuma
//! falha no caminho muda o vault nem perde texto.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::Sandbox;
use super::status::{commit, run, write};
use super::sync::{asked, configured, files, head, idle, pair, server, sync};
use crate::{Choice, Conflict, Git, GitError, Language, Mode, Side, Stop, Synced};

/// A hora que entra no nome das cópias.
const TIME: &str = "2026-12-27 143000";

fn copy(stem: &str) -> String {
    format!("{stem} (conflito {TIME})")
}

fn conflicts(git: &Git) -> Vec<Conflict> {
    match git.sync(Mode::Asked, &mut |_| {}) {
        Err(Stop::Conflicts(conflicts)) => conflicts,
        other => panic!("{other:?}"),
    }
}

fn resolve(git: &Git, conflicts: &[Conflict], choices: &[Choice]) -> Result<Synced, Stop> {
    git.resolve(conflicts, choices, Mode::Asked, TIME)
}

/// Os arquivos do vault, com o conteúdo.
fn tree(git: &Git) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, folder: &Path, found: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.ends_with(".git") {
                continue;
            }
            if path.is_dir() {
                walk(root, &path, found);
                continue;
            }
            let name = path.strip_prefix(root).unwrap().to_str().unwrap();
            found.insert(name.replace('\\', "/"), fs::read(&path).unwrap());
        }
    }
    let mut found = BTreeMap::new();
    walk(&git.root, &git.root, &mut found);
    found
}

/// O que há no disco, em texto, depois de conferir que nada ficou pela metade.
fn texts(git: &Git) -> BTreeMap<String, String> {
    assert!(!git.root.join(".git/scriba").exists());
    let tree = tree(git).into_iter();
    tree.map(|(path, bytes)| {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        assert!(!text.contains("<<<<<<<"), "{path}: {text}");
        (path, text)
    })
    .collect()
}

fn expected(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    let files = files.iter();
    files
        .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
        .collect()
}

/// Tudo o que uma falha não pode mudar.
fn snapshot(git: &Git) -> (BTreeMap<String, Vec<u8>>, String, String) {
    (tree(git), head(git), asked(git, &["status", "--porcelain"]))
}

fn text(contents: &str) -> Side {
    Side::Text(contents.to_owned())
}

fn remove(git: &Git, path: &str) {
    fs::remove_file(git.root.join(path)).unwrap();
}

/// Sete linhas diferentes por nota, para o Git reconhecer a renomeada.
fn lines(name: &str, third: &str) -> String {
    format!("{name} 1\n{name} 2\n{third}\n{name} 4\n{name} 5\n{name} 6\n{name} 7\n")
}

/// Depois da resposta, os dois computadores ficam iguais.
fn settle(server: &Git, a: &Git, b: &Git) {
    sync(b);
    sync(a);
    assert_eq!(texts(a), texts(b));
    idle(server, &[a, b]);
}

#[test]
fn each_choice_leaves_what_it_says() {
    let sandbox = Sandbox::new();
    let base = [("um.md", "0\n"), ("dois.md", "0\n"), ("três.md", "0\n")];
    let (server, a, b) = pair(&sandbox, &base);
    for (git, who) in [(&a, "a\n"), (&b, "b\n")] {
        for (path, _) in base {
            write(git, path, format!("{path} {who}").as_bytes());
        }
    }
    sync(&a);

    let found = conflicts(&b);
    let paths: Vec<_> = found.iter().map(|one| one.path.as_str()).collect();
    assert_eq!(paths, ["dois.md", "três.md", "um.md"]);
    for one in &found {
        assert_eq!(one.ours, text(&format!("{} b\n", one.path)));
        assert_eq!(one.theirs, text(&format!("{} a\n", one.path)));
    }
    let choices = [Choice::Ours, Choice::Theirs, Choice::Both];
    let synced = resolve(&b, &found, &choices).unwrap();
    let copy = format!("{}.md", copy("um"));
    assert_eq!(synced.received, files(&["três.md", &copy]));
    assert!(synced.sent.is_empty());
    assert_eq!(
        texts(&b),
        expected(&[
            ("dois.md", "dois.md b\n"),
            ("três.md", "três.md a\n"),
            ("um.md", "um.md b\n"),
            (&copy, "um.md a\n"),
        ])
    );
    assert_eq!(asked(&b, &["status", "--porcelain"]), "");
    let parents = asked(&b, &["rev-list", "--parents", "-1", "HEAD"]);
    assert_eq!(parents.split(' ').count(), 3);
    settle(&server, &a, &b);
}

#[test]
fn a_copy_never_takes_a_name_in_use() {
    let sandbox = Sandbox::new();
    let server = server(&sandbox);
    let vault = "Minhas notas/";
    let mut a = configured(sandbox.repository("a"), &server);
    a.prefix = vault.to_owned();
    write(&a, "Minhas notas/pasta/n.md", b"0\n");
    sync(&a);
    let mut b = sandbox.git(&sandbox.dir("b"));
    let clone = ["clone", "--quiet", server.root.to_str().unwrap(), "."];
    run(&b, &clone);
    b.prefix = vault.to_owned();
    let mut b = configured(b, &server);
    b.language = Language::English;

    let name = |number: &str| format!("Minhas notas/pasta/n (conflict {TIME}){number}.md");
    write(&a, "Minhas notas/pasta/n.md", b"a\n");
    // Um que vem do outro lado, um daqui e um que só está no disco daqui.
    write(&a, &name(""), b"de outra vez\n");
    write(&b, "Minhas notas/pasta/n.md", b"b\n");
    write(&b, &name(" 2"), b"daqui\n");
    write(&b, ".git/info/exclude", b"*3.md\n");
    write(&b, &name(" 3"), b"ignorada\n");
    sync(&a);

    let found = conflicts(&b);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].path.as_str(), "pasta/n.md");
    resolve(&b, &found, &[Choice::Both]).unwrap();
    let after = texts(&b);
    for (path, contents) in [
        ("Minhas notas/pasta/n.md".to_owned(), "b\n"),
        (name(""), "de outra vez\n"),
        (name(" 2"), "daqui\n"),
        (name(" 3"), "ignorada\n"),
        (name(" 4"), "a\n"),
    ] {
        assert_eq!(
            after.get(&path).map(String::as_str),
            Some(contents),
            "{path}"
        );
    }
}

#[test]
fn a_note_deleted_on_one_side_asks_which_one_to_keep() {
    let sandbox = Sandbox::new();
    let names = [
        "apagada lá",
        "apagada aqui",
        "lá vence",
        "aqui vence",
        "renomeada",
    ];
    let paths = names.map(|name| format!("{name}.md"));
    let base: Vec<_> = names.iter().map(|name| lines(name, "3")).collect();
    let base = paths.iter().zip(&base);
    let base: Vec<_> = base.map(|(path, text)| (&**path, &**text)).collect();
    let (server, a, b) = pair(&sandbox, &base);
    remove(&a, "apagada lá.md");
    write(&b, "apagada lá.md", b"mudada aqui\n");
    write(&a, "apagada aqui.md", "mudada lá\n".as_bytes());
    remove(&b, "apagada aqui.md");
    remove(&a, "lá vence.md");
    write(&b, "lá vence.md", b"mudada aqui 2\n");
    write(&a, "aqui vence.md", "mudada lá 2\n".as_bytes());
    remove(&b, "aqui vence.md");
    fs::rename(a.root.join("renomeada.md"), a.root.join("nova.md")).unwrap();
    remove(&b, "renomeada.md");
    sync(&a);

    let found = conflicts(&b);
    let sides: Vec<_> = found
        .iter()
        .map(|one| (one.path.as_str(), &one.ours, &one.theirs))
        .collect();
    let gone = &Side::Deleted;
    assert_eq!(
        sides,
        [
            ("apagada aqui.md", gone, &text("mudada lá\n")),
            ("apagada lá.md", &text("mudada aqui\n"), gone),
            ("aqui vence.md", gone, &text("mudada lá 2\n")),
            ("lá vence.md", &text("mudada aqui 2\n"), gone),
            ("nova.md", gone, &text(&lines("renomeada", "3"))),
        ]
    );
    use Choice::{Both, Ours, Theirs};
    resolve(&b, &found, &[Both, Both, Ours, Theirs, Ours]).unwrap();
    assert_eq!(
        texts(&b),
        expected(&[
            ("apagada aqui.md", "mudada lá\n"),
            ("apagada lá.md", "mudada aqui\n"),
        ])
    );
    settle(&server, &a, &b);
}

#[test]
fn an_image_changed_on_both_sides_keeps_its_extension_in_the_copy() {
    let sandbox = Sandbox::new();
    let (server, a, b) = pair(&sandbox, &[("foto.png", "\0 0")]);
    write(&a, "foto.png", b"\0 a");
    write(&b, "foto.png", b"\0 b");
    sync(&a);

    let found = conflicts(&b);
    let [one] = &found[..] else {
        panic!("{found:?}");
    };
    assert!(matches!((&one.ours, &one.theirs), (Side::Binary(x), Side::Binary(y)) if x != y));
    resolve(&b, &found, &[Choice::Both]).unwrap();
    let copy = format!("{}.png", copy("foto"));
    assert_eq!(
        texts(&b),
        expected(&[("foto.png", "\0 b"), (&copy, "\0 a")])
    );
    settle(&server, &a, &b);
}

#[test]
fn a_note_renamed_on_both_sides_keeps_both_names() {
    let sandbox = Sandbox::new();
    let (server, a, b) = pair(&sandbox, &[("n.md", &lines("n", "3"))]);
    for (git, name, third) in [(&a, "de a.md", "A"), (&b, "de b.md", "B")] {
        remove(git, "n.md");
        write(git, name, lines("n", third).as_bytes());
    }
    sync(&a);
    assert_eq!(sync(&b).received, files(&["de a.md"]));
    assert_eq!(
        texts(&b),
        expected(&[("de a.md", &lines("n", "A")), ("de b.md", &lines("n", "B"))])
    );
    settle(&server, &a, &b);
}

#[test]
fn a_new_note_under_the_other_sides_new_name_is_asked_without_marks() {
    let sandbox = Sandbox::new();
    let (server, a, b) = pair(&sandbox, &[("n.md", &lines("n", "3"))]);
    remove(&a, "n.md");
    write(&a, "de a.md", lines("n", "A").as_bytes());
    write(&a, "de b.md", b"outra\n");
    remove(&b, "n.md");
    write(&b, "de b.md", lines("n", "B").as_bytes());
    sync(&a);

    let found = conflicts(&b);
    let [one] = &found[..] else {
        panic!("{found:?}");
    };
    assert_eq!(one.path.as_str(), "de b.md");
    assert_eq!(one.ours, text(&lines("n", "B")));
    assert_eq!(one.theirs, text("outra\n"));
    resolve(&b, &found, &[Choice::Both]).unwrap();
    assert_eq!(
        texts(&b),
        expected(&[
            ("de a.md", &lines("n", "A")),
            ("de b.md", &lines("n", "B")),
            (&format!("{}.md", copy("de b")), "outra\n"),
        ])
    );
    settle(&server, &a, &b);
}

#[test]
fn a_folder_renamed_on_one_side_and_the_note_on_the_other_keeps_both_names() {
    // Quem renomeia a pasta é o de lá e depois o daqui.
    for folder_there in [true, false] {
        let sandbox = Sandbox::new();
        let base = [("x/n.md", &*lines("n", "3")), ("x/k.md", "k\n")];
        let (server, a, b) = pair(&sandbox, &base);
        let (folder, note) = if folder_there { (&a, &b) } else { (&b, &a) };
        fs::rename(folder.root.join("x"), folder.root.join("y")).unwrap();
        write(folder, "y/n.md", lines("n", "pasta").as_bytes());
        remove(note, "x/n.md");
        write(note, "x/m.md", lines("n", "nota").as_bytes());
        sync(&a);
        sync(&b);
        assert_eq!(
            texts(&b),
            expected(&[
                ("y/k.md", "k\n"),
                ("y/m.md", &lines("n", "nota")),
                ("y/n.md", &lines("n", "pasta")),
            ])
        );
        settle(&server, &a, &b);
    }
}

#[test]
fn a_collision_of_renames_takes_the_other_sides_merged_lines() {
    let sandbox = Sandbox::new();
    let base = [("n.md", &*lines("n", "3")), ("m.md", &*lines("m", "3"))];
    let (server, a, b) = pair(&sandbox, &base);
    // Cada lado renomeia uma nota para o mesmo nome e muda a que o outro renomeou.
    write(&a, "n.md", lines("n", "lá").as_bytes());
    fs::rename(a.root.join("m.md"), a.root.join("c.md")).unwrap();
    write(&b, "m.md", lines("m", "aqui").as_bytes());
    fs::rename(b.root.join("n.md"), b.root.join("c.md")).unwrap();
    sync(&a);

    let found = conflicts(&b);
    resolve(&b, &found, &[Choice::Both]).unwrap();
    assert_eq!(
        texts(&b),
        expected(&[
            ("c.md", &lines("n", "lá")),
            (&format!("{}.md", copy("c")), &lines("m", "aqui")),
        ])
    );
    settle(&server, &a, &b);
}

#[test]
fn a_rename_on_both_sides_keeps_the_lines_merged_from_another_rename() {
    let sandbox = Sandbox::new();
    let (first, second) = (lines("a", "3"), lines("b", "3"));
    let (server, a, b) = pair(&sandbox, &[("a.md", &first), ("b.md", &second)]);
    // Lá as duas são renomeadas, uma para o nome que a primeira ganha aqui.
    fs::rename(a.root.join("a.md"), a.root.join("d.md")).unwrap();
    remove(&a, "b.md");
    write(&a, "c.md", second.replace("b 6", "lá").as_bytes());
    fs::rename(b.root.join("a.md"), b.root.join("c.md")).unwrap();
    write(&b, "b.md", lines("b", "aqui").as_bytes());
    sync(&a);

    let found = conflicts(&b);
    let [one] = &found[..] else {
        panic!("{found:?}");
    };
    let merged = lines("b", "aqui").replace("b 6", "lá");
    assert_eq!(one.path.as_str(), "c.md");
    assert_eq!((&one.ours, &one.theirs), (&text(&first), &text(&merged)));
    resolve(&b, &found, &[Choice::Both]).unwrap();
    assert_eq!(
        texts(&b),
        expected(&[
            ("c.md", &first),
            ("d.md", &first),
            (&format!("{}.md", copy("c")), &merged),
        ])
    );
    settle(&server, &a, &b);
}

#[test]
fn a_note_renamed_into_a_dot_folder_on_one_side_keeps_both_names() {
    // Quem manda para a lixeira é o de lá e depois o daqui.
    for trash_there in [true, false] {
        let sandbox = Sandbox::new();
        let (server, a, b) = pair(&sandbox, &[("n.md", &lines("n", "3"))]);
        let (trash, named) = if trash_there { (&a, &b) } else { (&b, &a) };
        remove(trash, "n.md");
        write(trash, ".trash/n.md", lines("n", "lixo").as_bytes());
        remove(named, "n.md");
        write(named, "m.md", lines("n", "nota").as_bytes());
        sync(&a);
        sync(&b);
        assert_eq!(
            texts(&b),
            expected(&[
                (".trash/n.md", &lines("n", "lixo")),
                ("m.md", &lines("n", "nota")),
            ])
        );
        settle(&server, &a, &b);
    }
}

#[test]
fn a_note_moved_to_a_dot_folder_on_one_side_asks_before_losing_text() {
    let base = lines("n", "3");
    let moved = lines("n", "movida");
    let edited = base.replace("n 6", "viva");
    let copy = format!(".trash/{}.md", copy("n"));
    // Quem move é o de lá e depois o daqui. O nome oculto está livre ou já é
    // de outro arquivo do outro lado.
    for (mover_there, taken) in [(true, false), (false, false), (true, true), (false, true)] {
        let sandbox = Sandbox::new();
        let (server, a, b) = pair(&sandbox, &[("n.md", &base)]);
        let (mover, editor) = if mover_there { (&a, &b) } else { (&b, &a) };
        remove(mover, "n.md");
        write(editor, "n.md", edited.as_bytes());
        // Com o nome livre, os dois mudaram a nota, em linhas diferentes.
        let (trashed, kept) = if taken {
            write(mover, ".trash/n.md", base.as_bytes());
            write(editor, ".trash/n.md", b"outro\n");
            (&edited, "outro\n")
        } else {
            write(mover, ".trash/n.md", moved.as_bytes());
            (&moved, &*edited)
        };
        sync(&a);

        let found = conflicts(&b);
        let [one] = &found[..] else {
            panic!("{found:?}");
        };
        let (ours, theirs) = if mover_there {
            (kept, &**trashed)
        } else {
            (&**trashed, kept)
        };
        assert_eq!(one.path.as_str(), ".trash/n.md");
        assert_eq!((&one.ours, &one.theirs), (&text(ours), &text(theirs)));
        resolve(&b, &found, &[Choice::Both]).unwrap();
        assert_eq!(
            texts(&b),
            expected(&[(".trash/n.md", ours), (&copy, theirs)])
        );
        settle(&server, &a, &b);
    }
}

#[test]
fn names_that_differ_only_in_case_stop_before_any_question() {
    let sandbox = Sandbox::new();
    let (_, a, b) = pair(&sandbox, &[("n.md", "0\n")]);
    for (git, name) in [(&a, "Ata.md"), (&b, "ata.md")] {
        write(git, "n.md", name.as_bytes());
        write(git, name, name.as_bytes());
    }
    sync(&a);
    let result = b.sync(Mode::Asked, &mut |_| {});
    assert!(
        matches!(result, Err(Stop::Error(GitError::Other { .. }))),
        "{result:?}"
    );
}

#[test]
fn names_that_differ_only_in_case_stop_before_the_advance() {
    // Uma nota renomeada dos dois lados e, depois, duas notas novas.
    for (old, here, there) in [
        (Some("n.md"), "Reuniao.md", "reuniao.md"),
        (None, "Ênio.md", "ênio.md"),
    ] {
        let sandbox = Sandbox::new();
        let base = lines("n", "3");
        let (server, a, b) = pair(&sandbox, &[("n.md", &base)]);
        for (git, name, third) in [(&a, there, "lá"), (&b, here, "aqui")] {
            if let Some(old) = old {
                remove(git, old);
            }
            write(git, name, lines("n", third).as_bytes());
        }
        sync(&a);
        commit(&b);
        let before = snapshot(&b);
        let result = b.sync(Mode::Asked, &mut |_| {});
        let Err(Stop::Error(GitError::Other { message, .. })) = &result else {
            panic!("{result:?}");
        };
        assert!(
            message.contains(here) && message.contains(there),
            "{message}"
        );
        assert_eq!(snapshot(&b), before);
        texts(&b);
        // Com outro nome aqui, os dois textos chegam.
        fs::rename(b.root.join(here), b.root.join("outra.md")).unwrap();
        settle(&server, &a, &b);
        let after = texts(&b);
        assert_eq!(after.get("outra.md"), Some(&lines("n", "aqui")));
        assert_eq!(after.get(there), Some(&lines("n", "lá")));
    }
}

#[test]
fn other_shapes_of_conflict_stop_without_changing_anything() {
    let stopped = |git: &Git, said: &str| {
        let before = snapshot(git);
        let result = git.sync(Mode::Asked, &mut |_| {});
        let Err(Stop::Error(GitError::Other { message, .. })) = &result else {
            panic!("{result:?}");
        };
        assert!(message.contains(said), "{message}");
        assert_eq!(snapshot(git).0, before.0);
        texts(git);
    };

    let sandbox = Sandbox::new();
    let (_, a, b) = pair(&sandbox, &[("n.md", "n\n")]);
    write(&a, "c.md", "é um arquivo\n".as_bytes());
    write(&b, "c.md/d.md", "é uma pasta\n".as_bytes());
    sync(&a);
    commit(&b);
    let before = head(&b);
    stopped(&b, "directory in the way");
    assert_eq!(head(&b), before);

    // A renomeada daqui cai numa nota nova de lá, e as duas mexeram na linha.
    let sandbox = Sandbox::new();
    let (_, a, b) = pair(&sandbox, &[("n.md", &lines("n", "3"))]);
    write(&a, "n.md", lines("n", "lá").as_bytes());
    write(&a, "a.md", b"outra\n");
    remove(&b, "n.md");
    write(&b, "a.md", lines("n", "aqui").as_bytes());
    sync(&a);
    commit(&b);
    let before = head(&b);
    stopped(&b, "collides with another path");
    assert_eq!(head(&b), before);

    // Movida para um nome oculto em uso, com a mesma linha mudada: o texto de
    // um lado já viria com marcas.
    let sandbox = Sandbox::new();
    let (_, a, b) = pair(&sandbox, &[("n.md", &lines("n", "3"))]);
    remove(&a, "n.md");
    write(&a, ".trash/n.md", lines("n", "lá").as_bytes());
    write(&b, "n.md", lines("n", "aqui").as_bytes());
    write(&b, ".trash/n.md", b"outro\n");
    sync(&a);
    commit(&b);
    let before = head(&b);
    stopped(&b, "collides with another path");
    assert_eq!(head(&b), before);
}

#[test]
fn a_failure_in_any_step_leaves_the_vault_and_head_as_they_were() {
    let sandbox = Sandbox::new();
    let renamed = lines("r", "3");
    let (server, a, b) = pair(&sandbox, &[("n.md", "0\n"), ("r.md", &renamed)]);
    write(&a, "n.md", b"a\n");
    write(&a, "nova.md", b"de a\n");
    write(&b, "n.md", b"b\n");
    // Uma renomeada dos dois lados é relida de cada commit.
    for (git, name) in [(&a, "de a.md"), (&b, "de b.md")] {
        fs::rename(git.root.join("r.md"), git.root.join(name)).unwrap();
    }
    sync(&a);
    let found = conflicts(&b);
    let before = snapshot(&b);
    let failed = |git: &Git, step: &str| {
        let result = resolve(git, &found, &[Choice::Both]);
        assert!(matches!(result, Err(Stop::Error(_))), "{step}: {result:?}");
        assert_eq!(snapshot(&b), before, "{step}");
        texts(&b);
    };
    for step in [
        "rev-parse",
        "merge-base",
        "diff-tree",
        "merge-tree",
        "ls-tree",
        "cat-file",
        "read-tree",
        "update-index",
        "ls-files",
        "write-tree",
        "commit-tree",
        "merge",
    ] {
        let mut git = b.clone();
        git.fails = Some(step);
        failed(&git, step);
    }
    // Uma nota ignorada daqui que o avanço trocaria.
    write(&b, ".git/info/exclude", b"nova.md\n");
    write(&b, "nova.md", "só daqui\n".as_bytes());
    let ignored = snapshot(&b);
    let result = resolve(&b, &found, &[Choice::Both]);
    assert!(
        matches!(result, Err(Stop::Error(GitError::Blocked(_)))),
        "{result:?}"
    );
    assert_eq!(snapshot(&b), ignored);
    remove(&b, "nova.md");
    // Sem quem assine.
    run(&b, &["config", "--unset", "user.name"]);
    failed(&b, "identity");
    b.set_identity("Ana", "ana@exemplo.org").unwrap();

    resolve(&b, &found, &[Choice::Both]).unwrap();
    settle(&server, &a, &b);
}

#[test]
fn a_side_changed_since_the_question_is_asked_again() {
    let sandbox = Sandbox::new();
    let (server, a, b) = pair(&sandbox, &[("n.md", "0\n")]);
    write(&a, "n.md", b"a\n");
    write(&b, "n.md", b"b\n");
    sync(&a);
    let first = conflicts(&b);

    let again = |conflicts: &[Conflict], choices: &[Choice]| match resolve(&b, conflicts, choices) {
        Err(Stop::Conflicts(conflicts)) => conflicts,
        other => panic!("{other:?}"),
    };
    // Sem resposta para todas.
    assert_eq!(again(&first, &[]), first);
    write(&b, "n.md", b"b de novo\n");
    let second = again(&first, &[Choice::Theirs]);
    assert_eq!(second[0].ours, text("b de novo\n"));
    assert_eq!(texts(&b), expected(&[("n.md", "b de novo\n")]));

    write(&a, "n.md", b"a de novo\n");
    sync(&a);
    run(&b, &["fetch", "--quiet"]);
    let third = again(&second, &[Choice::Theirs]);
    assert_eq!(third[0].theirs, text("a de novo\n"));
    resolve(&b, &third, &[Choice::Both]).unwrap();
    settle(&server, &a, &b);
}

/// Um gerador de números repetível, sem crate novo.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % limit
    }

    /// Algumas linhas de `base`, algumas próprias de `side`, com os dois fins de
    /// linha e nem sempre com um no fim.
    fn text(&mut self, base: &str, side: &str) -> String {
        let end = if self.below(3) == 0 { "\r\n" } else { "\n" };
        let mut lines: Vec<String> = base.lines().map(str::to_owned).collect();
        lines.retain(|_| self.below(4) != 0);
        for number in 0..self.below(4) {
            let at = self.below(lines.len() as u64 + 1) as usize;
            lines.insert(at, format!("{side} {number} {}", self.below(100)));
        }
        let mut text = lines.join(end);
        if self.below(4) != 0 && !text.is_empty() {
            text.push_str(end);
        }
        text
    }
}

#[test]
fn keeping_both_never_loses_a_line() {
    let sandbox = Sandbox::new();
    let mut random = Random(0x5eed_1234_abcd_9876);
    let cases: Vec<_> = (0..30)
        .map(|case| {
            let base: String = (0..random.below(6))
                .map(|line| format!("base {case} {line}\n"))
                .collect();
            let ours = random.text(&base, "aqui");
            let theirs = random.text(&base, "lá");
            (format!("nota {case}"), base, ours, theirs)
        })
        .collect();
    let paths: Vec<_> = cases.iter().map(|case| format!("{}.md", case.0)).collect();
    let base = paths.iter().zip(&cases);
    let base: Vec<_> = base.map(|(path, case)| (&**path, &*case.1)).collect();
    let (server, a, b) = pair(&sandbox, &base);
    for (path, (_, _, ours, theirs)) in paths.iter().zip(&cases) {
        write(&a, path, theirs.as_bytes());
        write(&b, path, ours.as_bytes());
    }
    sync(&a);

    let found = conflicts(&b);
    assert!(found.len() > 10, "{}", found.len());
    resolve(&b, &found, &vec![Choice::Both; found.len()]).unwrap();
    let after = texts(&b);
    for (name, base, ours, theirs) in &cases {
        let path = format!("{name}.md");
        let kept = [&path, &format!("{}.md", copy(name))]
            .map(|path| after.get(path).cloned().unwrap_or_default())
            .join("\n");
        let asked = found.iter().any(|one| one.path.as_str() == path);
        for line in ours.lines().chain(theirs.lines()) {
            // Sem conflito, a linha do ancestral que um lado tirou sai.
            let expected = asked || !base.lines().any(|old| old == line);
            assert!(
                !expected || kept.lines().any(|found| found == line),
                "{name}: {line}"
            );
        }
    }
    settle(&server, &a, &b);
}
