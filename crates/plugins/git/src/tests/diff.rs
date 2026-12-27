use std::fs;

use scriba_core::vault::VaultPath;

use super::Sandbox;
use super::status::{commit, run, write};
use crate::{ChangeKind, Diff, Git, Line};

fn diff(git: &Git, path: &str) -> Diff {
    git.diff(&VaultPath::new(path).unwrap(), None).unwrap()
}

/// Cada bloco como as linhas puladas e `(antigo, novo, texto)`.
type Block = (u32, Vec<(u32, u32, String)>);

/// Zero marca o lado em que a linha não existe.
fn blocks(git: &Git, path: &str) -> Vec<Block> {
    let Diff::Text(hunks) = diff(git, path) else {
        panic!("{path} não é texto");
    };
    let line = |line: Line| (line.old.unwrap_or(0), line.new.unwrap_or(0), line.text);
    hunks
        .into_iter()
        .map(|hunk| (hunk.skipped, hunk.lines.into_iter().map(line).collect()))
        .collect()
}

fn lines(expected: &[(u32, u32, &str)]) -> Vec<(u32, u32, String)> {
    expected
        .iter()
        .map(|(old, new, text)| (*old, *new, (*text).to_owned()))
        .collect()
}

fn numbered(range: std::ops::RangeInclusive<u32>) -> String {
    range.map(|n| format!("{n}\n")).collect()
}

#[test]
fn blocks_carry_the_numbers_of_both_sides() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    write(&git, "a [1].md", numbered(1..=30).as_bytes());
    commit(&git);
    let changed = numbered(1..=30)
        .replace("\n10\n", "\ndez\n")
        .replace("\n25\n", "\n25\n-- novo\n");
    write(&git, "a [1].md", changed.as_bytes());
    assert_eq!(
        blocks(&git, "a [1].md"),
        [
            (
                6,
                lines(&[
                    (7, 7, "7"),
                    (8, 8, "8"),
                    (9, 9, "9"),
                    (10, 0, "10"),
                    (0, 10, "dez"),
                    (11, 11, "11"),
                    (12, 12, "12"),
                    (13, 13, "13"),
                ])
            ),
            (
                9,
                lines(&[
                    (23, 23, "23"),
                    (24, 24, "24"),
                    (25, 25, "25"),
                    (0, 26, "-- novo"),
                    (26, 27, "26"),
                    (27, 28, "27"),
                    (28, 29, "28"),
                ])
            ),
        ]
    );
}

#[test]
fn new_and_deleted_notes_are_whole() {
    let sandbox = Sandbox::new();
    let mut git = sandbox.repository("repo");
    write(&git, "v/sai.md", b"a\nb\n");
    git.prefix = "v/".to_owned();
    // Sem nenhum commit.
    let whole = [(0, lines(&[(0, 1, "a"), (0, 2, "b")]))];
    assert_eq!(blocks(&git, "sai.md"), whole);
    commit(&git);
    write(&git, "v/nova.md", b"a\r\nb");
    assert_eq!(blocks(&git, "nova.md"), whole);
    // O nome de uma nota não vira uma falha de rede.
    write(&git, "v/Connection refused.md", b"a\r\nb");
    assert_eq!(blocks(&git, "Connection refused.md"), whole);
    write(&git, "v/vazia.md", b"");
    assert_eq!(blocks(&git, "vazia.md"), []);
    fs::remove_file(git.root.join("v/sai.md")).unwrap();
    let gone = [(0, lines(&[(1, 0, "a"), (2, 0, "b")]))];
    assert_eq!(blocks(&git, "sai.md"), gone);
}

#[test]
fn a_note_out_of_the_index_is_compared_with_the_disk() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    write(&git, "pasta/solta [1].md", b"a\n");
    commit(&git);
    run(&git, &["rm", "--quiet", "--cached", "-r", "pasta"]);
    write(&git, "pasta/solta [1].md", b"a\nb\n");
    let added = [(0, lines(&[(1, 1, "a"), (0, 2, "b")]))];
    assert_eq!(blocks(&git, "pasta/solta [1].md"), added);
}

#[test]
fn a_renamed_note_is_compared_with_its_old_name() {
    let sandbox = Sandbox::new();
    let mut git = sandbox.repository("repo");
    write(&git, "v/antiga.md", b"a\nb\n");
    commit(&git);
    run(&git, &["mv", "v/antiga.md", "v/nova.md"]);
    git.prefix = "v/".to_owned();
    let nova = VaultPath::new("nova.md").unwrap();
    let from = |git: &Git| git.status().unwrap().renamed_from(&nova).cloned();
    let old = from(&git);
    assert_eq!(old, VaultPath::new("antiga.md").ok());
    let hunks = |git: &Git| git.diff(&nova, old.as_ref()).unwrap();
    assert_eq!(hunks(&git), Diff::Text(Vec::new()));
    write(&git, "v/nova.md", b"a\nb\nc\n");
    let Diff::Text(changed) = hunks(&git) else {
        panic!("não é texto");
    };
    let line = |old, new, text: &str| Line {
        old,
        new,
        text: text.to_owned(),
    };
    let expected = [
        line(Some(1), Some(1), "a"),
        line(Some(2), Some(2), "b"),
        line(None, Some(3), "c"),
    ];
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].lines, expected);
}

#[test]
fn a_broken_repository_is_an_error_and_not_a_new_note() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    write(&git, "n.md", b"a\n");
    fs::remove_dir_all(git.root.join(".git")).unwrap();
    assert!(git.diff(&VaultPath::new("n.md").unwrap(), None).is_err());
}

#[test]
fn line_endings_and_a_missing_one_are_not_text() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    write(&git, "crlf.md", b"a\r\nb\r\n");
    write(&git, "fim.md", b"a\nb");
    commit(&git);
    write(&git, "crlf.md", b"a\r\nc\r\n");
    write(&git, "fim.md", b"a\nc");
    let changed = [(0, lines(&[(1, 1, "a"), (2, 0, "b"), (0, 2, "c")]))];
    assert_eq!(blocks(&git, "crlf.md"), changed);
    assert_eq!(blocks(&git, "fim.md"), changed);
}

#[test]
fn autocrlf_may_list_a_note_that_has_no_difference() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    write(&git, "n.md", b"a\nb\n");
    commit(&git);
    run(&git, &["config", "core.autocrlf", "true"]);
    // O Git a grava com CRLF, e o Scriba a regrava com LF.
    fs::remove_file(git.root.join("n.md")).unwrap();
    run(&git, &["checkout", "--quiet", "n.md"]);
    write(&git, "n.md", b"a\nb\n");
    let changes = git.status().unwrap().changes;
    let kinds: Vec<_> = changes.into_iter().map(|change| change.kind).collect();
    assert_eq!(kinds, [ChangeKind::Edited]);
    assert_eq!(blocks(&git, "n.md"), []);
    write(&git, "n.md", b"a\nc\n");
    let changed = [(0, lines(&[(1, 1, "a"), (2, 0, "b"), (0, 2, "c")]))];
    assert_eq!(blocks(&git, "n.md"), changed);
}

#[test]
fn a_note_committed_with_crlf_is_not_rewritten_by_autocrlf() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    run(&git, &["config", "core.autocrlf", "false"]);
    let text = numbered(1..=20).replace('\n', "\r\n");
    write(&git, "n.md", text.as_bytes());
    commit(&git);
    run(&git, &["config", "core.autocrlf", "true"]);
    write(&git, "n.md", text.replace("\n10\r", "\ndez\r").as_bytes());
    let around = [
        (7, 7, "7"),
        (8, 8, "8"),
        (9, 9, "9"),
        (10, 0, "10"),
        (0, 10, "dez"),
        (11, 11, "11"),
        (12, 12, "12"),
        (13, 13, "13"),
    ];
    assert_eq!(blocks(&git, "n.md"), [(6, lines(&around))]);
}

#[test]
fn what_is_not_text_is_told_by_its_sizes() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    write(&git, "foto.png", b"\x89PNG\0\x01");
    write(&git, "sai.png", b"\0\0");
    commit(&git);
    write(&git, "foto.png", b"\x89PNG\0\x01\x02");
    write(&git, "nova.png", b"\xff\xfe\0");
    fs::remove_file(git.root.join("sai.png")).unwrap();
    for (path, before, after) in [("foto.png", 6, 7), ("nova.png", 0, 3), ("sai.png", 2, 0)] {
        assert_eq!(diff(&git, path), Diff::Binary { before, after }, "{path}");
    }
}

#[test]
fn a_blank_line_stays_in_its_block_whatever_the_settings() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    run(&git, &["config", "diff.suppressBlankEmpty", "true"]);
    write(&git, "n.md", b"a\n\nb\n");
    commit(&git);
    write(&git, "n.md", b"a\n\nc\n");
    let changed = [(1, 1, "a"), (2, 2, ""), (3, 0, "b"), (0, 3, "c")];
    assert_eq!(blocks(&git, "n.md"), [(0, lines(&changed))]);
}

#[test]
fn the_committed_bytes_come_back_from_a_vault_inside_the_repository() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    write(&git, "vault/nota [1].md", b"um\r\n");
    write(&git, "vault/foto.png", b"\x89PNG\0um");
    commit(&git);
    let mut git = git;
    git.prefix = "vault/".to_owned();
    write(&git, "vault/nova.md", b"x");
    let committed = |path: &str| git.committed(&VaultPath::new(path).unwrap()).unwrap();

    assert_eq!(committed("nota [1].md").as_deref(), Some(&b"um\r\n"[..]));
    assert_eq!(committed("foto.png").as_deref(), Some(&b"\x89PNG\0um"[..]));
    assert_eq!(committed("nova.md"), None);
}
