//! O que muda de nome ou de pasta: nenhum texto some, nenhuma nota leva marcas,
//! e o que não tem resposta por nota para sem mudar nada.

use std::fs;

use super::Sandbox;
use super::conflict::{
    conflicts, copy, expected, lines, remove, resolve, settle, snapshot, text, texts,
};
use super::status::{commit, run, write};
use super::sync::{files, head, pair, sync};
use crate::{Choice, Git, GitError, Mode, Stop};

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
fn a_folder_that_became_hidden_on_one_side_asks_about_its_notes() {
    let copied = format!(".arq/{}.md", copy("nova"));
    for mover_there in [true, false] {
        let sandbox = Sandbox::new();
        let base = [("x/k.md", &*lines("k", "3")), ("z.md", &*lines("z", "3"))];
        let (server, a, b) = pair(&sandbox, &base);
        let (mover, other) = if mover_there { (&a, &b) } else { (&b, &a) };
        // A mesma nota criada na pasta dos dois lados, antes de um a esconder.
        write(mover, "x/nova.md", b"de quem moveu\n");
        fs::rename(mover.root.join("x"), mover.root.join(".arq")).unwrap();
        write(other, "x/nova.md", b"do outro\n");
        // E uma que o outro lado leva para a pasta, com a mesma linha mudada.
        write(mover, "z.md", lines("z", "moveu").as_bytes());
        remove(other, "z.md");
        write(other, "x/z.md", lines("z", "outro").as_bytes());
        sync(&a);

        let found = conflicts(&b);
        let paths: Vec<_> = found.iter().map(|one| one.path.as_str()).collect();
        assert_eq!(paths, [".arq/nova.md", ".arq/z.md"]);
        resolve(&b, &found, &[Choice::Both, Choice::Both]).unwrap();
        let after = texts(&b);
        let (here, there) = if mover_there {
            ("do outro\n", "de quem moveu\n")
        } else {
            ("de quem moveu\n", "do outro\n")
        };
        assert_eq!(after.get(".arq/nova.md").map(String::as_str), Some(here));
        assert_eq!(after.get(&copied).map(String::as_str), Some(there));
        for third in ["moveu", "outro"] {
            assert!(after.values().any(|text| *text == lines("z", third)));
        }
        settle(&server, &a, &b);
    }
}

#[test]
fn a_question_whose_answer_undoes_the_case_pair_is_asked() {
    let sandbox = Sandbox::new();
    let (server, a, b) = pair(&sandbox, &[("ata.md", "uma linha\n")]);
    // Trocada por outra, o Git não vê uma renomeação.
    run(&a, &["mv", "--force", "ata.md", "Ata.md"]);
    write(&a, "Ata.md", b"reescrita\n");
    commit(&a);
    write(&b, "ata.md", b"editada\n");
    sync(&a);
    let found = conflicts(&b);
    let refused = resolve(&b, &found, &[Choice::Ours]);
    assert!(matches!(refused, Err(Stop::Error(_))), "{refused:?}");
    assert_eq!(texts(&b), expected(&[("ata.md", "editada\n")]));
    resolve(&b, &found, &[Choice::Theirs]).unwrap();
    assert_eq!(texts(&b), expected(&[("Ata.md", "reescrita\n")]));
    settle(&server, &a, &b);
}
