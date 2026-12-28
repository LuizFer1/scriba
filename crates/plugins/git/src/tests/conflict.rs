//! O que vira pergunta, o que cada resposta deixa no disco, e que nenhuma
//! falha no caminho muda o vault nem perde texto.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use super::Sandbox;
use super::status::{run, write};
use super::sync::{asked, configured, files, head, idle, pair, server, sync};
use crate::{Choice, Conflict, Git, GitError, Language, Mode, Side, Stop, Synced};

/// A hora que entra no nome das cópias.
const TIME: &str = "2026-12-27 143000";

pub(super) fn copy(stem: &str) -> String {
    format!("{stem} (conflito {TIME})")
}

pub(super) fn conflicts(git: &Git) -> Vec<Conflict> {
    match git.sync(Mode::Asked, &mut |_| {}) {
        Err(Stop::Conflicts(conflicts)) => conflicts,
        other => panic!("{other:?}"),
    }
}

pub(super) fn resolve(
    git: &Git,
    conflicts: &[Conflict],
    choices: &[Choice],
) -> Result<Synced, Stop> {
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
pub(super) fn texts(git: &Git) -> BTreeMap<String, String> {
    assert!(!git.root.join(".git/scriba").exists());
    let tree = tree(git).into_iter();
    tree.map(|(path, bytes)| {
        let text = String::from_utf8_lossy(&bytes).into_owned();
        assert!(!text.contains("<<<<<<<"), "{path}: {text}");
        (path, text)
    })
    .collect()
}

pub(super) fn expected(files: &[(&str, &str)]) -> BTreeMap<String, String> {
    let files = files.iter();
    files
        .map(|(path, text)| ((*path).to_owned(), (*text).to_owned()))
        .collect()
}

/// Tudo o que uma falha não pode mudar.
pub(super) fn snapshot(git: &Git) -> (BTreeMap<String, Vec<u8>>, String, String) {
    (tree(git), head(git), asked(git, &["status", "--porcelain"]))
}

pub(super) fn text(contents: &str) -> Side {
    Side::Text(contents.to_owned())
}

pub(super) fn remove(git: &Git, path: &str) {
    fs::remove_file(git.root.join(path)).unwrap();
}

/// Sete linhas diferentes por nota, para o Git reconhecer a renomeada.
pub(super) fn lines(name: &str, third: &str) -> String {
    format!("{name} 1\n{name} 2\n{third}\n{name} 4\n{name} 5\n{name} 6\n{name} 7\n")
}

/// Depois da resposta, os dois computadores ficam iguais.
pub(super) fn settle(server: &Git, a: &Git, b: &Git) {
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
fn a_copy_of_a_drawing_is_still_a_drawing() {
    let sandbox = Sandbox::new();
    let (_server, a, mut b) = pair(&sandbox, &[("d.excalidraw.md", "base\n")]);
    write(&a, "d.excalidraw.md", b"a\n");
    write(&b, "d.excalidraw.md", b"b\n");
    write(&b, &format!("{}.excalidraw.md", copy("d")), b"outra\n");
    sync(&a);
    b.suffixes = vec!["excalidraw", "excalidraw.md"];
    let found = conflicts(&b);
    resolve(&b, &found, &[Choice::Both]).unwrap();
    let after = texts(&b);
    let second = format!("{} 2.excalidraw.md", copy("d"));
    assert_eq!(
        after.get(&second).map(String::as_str),
        Some("a\n"),
        "{after:?}"
    );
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
fn the_two_sides_of_a_conflict_are_compared() {
    let sandbox = Sandbox::new();
    let (_, a, b) = pair(&sandbox, &[("a.md", "um\n")]);
    write(&a, "a.md", "de lá\n".as_bytes());
    write(&b, "a.md", b"daqui\n");
    sync(&a);
    let found = conflicts(&b);
    // A pasta de uma junção em curso.
    let merge = b.scratch().unwrap();
    fs::write(merge.0.join("index"), "").unwrap();

    let hunks = b.compare("daqui\n", "de lá\n").unwrap();

    assert!(merge.0.join("index").exists());
    drop(merge);

    let lines: Vec<_> = hunks[0]
        .lines
        .iter()
        .map(|line| (line.old, line.new, line.text.as_str()))
        .collect();
    assert_eq!(lines, [(Some(1), None, "daqui"), (None, Some(1), "de lá")]);
    assert_eq!(found.len(), 1);
    let left = fs::read_dir(b.root.join(".git")).unwrap();
    let mut names = left.map(|entry| entry.unwrap().file_name());
    assert!(!names.any(|name| name.to_string_lossy().starts_with("scriba")));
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
