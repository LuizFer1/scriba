//! Um repositório local vazio faz o papel do servidor, e cada "computador" é um
//! vault com o seu repositório.

use std::collections::BTreeSet;
use std::fs;

use scriba_core::vault::VaultPath;

use super::Sandbox;
use super::status::{commit, run, write};
use crate::testing::bare;
use crate::{Conflict, Git, GitError, Language, Limits, Mode, Side, Step, Stop, Synced};

pub(super) fn server(sandbox: &Sandbox) -> Git {
    let git = bare(&sandbox.dir("servidor.git"), sandbox.0.path());
    let init = ["init", "--quiet", "--bare", "-b", "main"];
    git.run(init, Limits::LOCAL).unwrap();
    git
}

pub(super) fn configured(git: Git, server: &Git) -> Git {
    git.set_identity("Ana", "ana@exemplo.org").unwrap();
    git.set_remote(server.root.to_str().unwrap()).unwrap();
    git
}

pub(super) fn computer(sandbox: &Sandbox, name: &str, server: &Git) -> Git {
    let git = sandbox.git(&sandbox.dir(name));
    git.new_repository().unwrap();
    configured(git, server)
}

/// Dois computadores com os mesmos arquivos já sincronizados.
pub(super) fn pair(sandbox: &Sandbox, files: &[(&str, &str)]) -> (Git, Git, Git) {
    let server = server(sandbox);
    let a = computer(sandbox, "a", &server);
    let b = computer(sandbox, "b", &server);
    for (path, contents) in files {
        write(&a, path, contents.as_bytes());
    }
    sync(&a);
    sync(&b);
    (server, a, b)
}

pub(super) fn sync(git: &Git) -> Synced {
    git.sync(Mode::Asked, &mut |_| {}).unwrap()
}

/// O resultado e os passos ditos; `before` roda antes de cada um.
fn watched(git: &Git, mut before: impl FnMut(Step)) -> (Result<Synced, Stop>, Vec<Step>) {
    let mut steps = Vec::new();
    let result = git.sync(Mode::Asked, &mut |step| {
        before(step);
        steps.push(step);
    });
    (result, steps)
}

fn read(git: &Git, path: &str) -> String {
    fs::read_to_string(git.root.join(path)).unwrap()
}

pub(super) fn asked(git: &Git, args: &[&str]) -> String {
    let output = git.run(args, Limits::READ).unwrap();
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

pub(super) fn head(git: &Git) -> String {
    asked(git, &["rev-parse", "HEAD"])
}

pub(super) fn kept(git: &Git, path: &str) -> String {
    asked(git, &["show", &format!("HEAD:{path}")])
}

pub(super) fn files(paths: &[&str]) -> BTreeSet<VaultPath> {
    let paths = paths.iter().map(|path| VaultPath::new(path).unwrap());
    paths.collect()
}

pub(super) fn synced(saved: &[&str], received: &[&str], sent: &[&str]) -> Synced {
    Synced {
        saved: files(saved),
        received: files(received),
        sent: files(sent),
    }
}

/// Sem nada novo, ninguém guarda, recebe, envia nem fica com algo a enviar.
pub(super) fn idle(server: &Git, computers: &[&Git]) {
    let before = head(server);
    for _ in 0..2 {
        for git in computers {
            assert_eq!(sync(git), Synced::default(), "{:?}", git.root);
            let unsent = git.status().unwrap().unsent;
            assert_eq!(unsent, files(&[]), "{:?}", git.root);
        }
    }
    assert_eq!(head(server), before);
}

fn count(steps: &[Step], wanted: fn(&Step) -> bool) -> usize {
    steps.iter().filter(|step| wanted(step)).count()
}

fn receiving(step: &Step) -> bool {
    matches!(step, Step::Receiving { .. })
}

fn hook(git: &Git, name: &str, script: &str) {
    let path = git.root.join(".git/hooks").join(name);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, format!("#!/bin/sh\n{script}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    }
}

#[test]
fn the_first_time_sends_everything_and_then_nothing_changes() {
    let sandbox = Sandbox::new();
    let server = server(&sandbox);
    let git = computer(&sandbox, "a", &server);
    write(&git, "um.md", b"1\n");
    write(&git, "pasta/dois.md", b"2\n");
    write(&git, ".scriba/config.json", b"{}");
    write(&git, ".scriba/session.json", b"{}");

    let all = [".scriba/config.json", "pasta/dois.md", "um.md"];
    let (result, steps) = watched(&git, |_| {});
    assert_eq!(result, Ok(synced(&all, &[], &all)));
    assert_eq!(
        steps,
        [Step::Saving, Step::Receiving { saved: 3 }, Step::Sending]
    );
    assert_eq!(head(&server), head(&git));
    assert_eq!(
        asked(&git, &["log", "--format=%s"]),
        "Scriba: dois e mais 1"
    );
    let status = git.status().unwrap();
    assert_eq!(status.unsent, files(&[]));
    assert!(status.changes.is_empty());
    let upstream = ["rev-parse", "--abbrev-ref", "main@{upstream}"];
    assert_eq!(asked(&git, &upstream), "origin/main");

    let before = head(&git);
    let (result, steps) = watched(&git, |_| {});
    assert_eq!(result, Ok(Synced::default()));
    assert_eq!(steps, [Step::Saving, Step::Receiving { saved: 0 }]);
    assert_eq!(head(&git), before);
}

#[test]
fn one_side_only_sends_and_the_other_only_receives() {
    let sandbox = Sandbox::new();
    let (server, a, mut b) = pair(&sandbox, &[("n.md", "1\n")]);
    assert_eq!(read(&b, "n.md"), "1\n");
    write(&a, "n.md", b"2\n");
    write(&a, "outra.md", b"x\n");
    b.language = Language::English;
    let changed = ["n.md", "outra.md"];
    assert_eq!(sync(&a), synced(&changed, &[], &changed));
    assert_eq!(sync(&b), synced(&[], &changed, &[]));
    assert_eq!(read(&b, "n.md"), "2\n");
    assert_eq!(head(&b), head(&server));

    fs::remove_file(b.root.join("outra.md")).unwrap();
    write(&b, "n.md", b"3\n");
    sync(&b);
    let subject = ["log", "-1", "--format=%s"];
    assert_eq!(asked(&b, &subject), "Scriba: n and 1 more");
}

#[test]
fn changes_on_both_sides_are_joined() {
    let sandbox = Sandbox::new();
    let base = "1\n2\n3\n4\n5\n";
    let (server, a, b) = pair(&sandbox, &[("n.md", base)]);
    write(&a, "n.md", b"um\n2\n3\n4\n5\n");
    write(&a, "de a.md", b"a\n");
    write(&b, "n.md", b"1\n2\n3\n4\ncinco\n");
    write(&b, "de b.md", b"b\n");
    sync(&a);
    let mine = ["de b.md", "n.md"];
    assert_eq!(sync(&b), synced(&mine, &["de a.md", "n.md"], &mine));
    assert_eq!(read(&b, "n.md"), "um\n2\n3\n4\ncinco\n");
    assert_eq!(read(&b, "de a.md"), "a\n");
    assert_eq!(head(&server), head(&b));
    let parents = asked(&b, &["rev-list", "--parents", "-1", "HEAD"]);
    assert_eq!(parents.split(' ').count(), 3);
    assert_eq!(asked(&b, &["log", "-1", "--format=%s"]), "Scriba: junção");
    assert!(b.status().unwrap().changes.is_empty());
    sync(&a);
    assert_eq!(read(&a, "n.md"), "um\n2\n3\n4\ncinco\n");
}

#[test]
fn a_note_changed_in_the_same_place_stops_without_touching_anything() {
    let sandbox = Sandbox::new();
    let (server, a, b) = pair(&sandbox, &[("n.md", "1\n")]);
    write(&a, "n.md", b"de a\n");
    write(&a, "nova.md", b"a\n");
    write(&b, "n.md", b"de b\n");
    sync(&a);
    let (result, _) = watched(&b, |_| {});
    let conflict = Conflict {
        path: VaultPath::new("n.md").unwrap(),
        ours: Side::Text("de b\n".into()),
        theirs: Side::Text("de a\n".into()),
    };
    assert_eq!(result, Err(Stop::Conflicts(vec![conflict])));
    assert_eq!(read(&b, "n.md"), "de b\n");
    assert!(!b.root.join("nova.md").exists());
    assert_eq!(kept(&b, "n.md"), "de b");
    assert_eq!(head(&server), head(&a));
    assert_eq!(b.check_idle(), Ok(()));
    assert!(b.status().unwrap().changes.is_empty());
    let left = fs::read_dir(b.root.join(".git")).unwrap();
    let scratch = left.filter(|entry| {
        let name = entry.as_ref().unwrap().file_name();
        name.to_string_lossy().starts_with("scriba")
    });
    assert_eq!(scratch.count(), 0);
}

#[test]
fn a_server_that_moves_during_the_send_is_tried_three_times() {
    for advances in [2, 4] {
        let sandbox = Sandbox::new();
        let (server, a, b) = pair(&sandbox, &[("n.md", "1\n")]);
        write(&b, "de b.md", b"b\n");
        let mut left = advances;
        let (result, steps) = watched(&b, |step| {
            if step == Step::Sending && left > 0 {
                left -= 1;
                write(&a, &format!("de a {left}.md"), b"a\n");
                sync(&a);
            }
        });
        assert_eq!(count(&steps, |step| *step == Step::Sending), 3);
        if advances == 2 {
            let synced = result.unwrap();
            assert_eq!(synced.sent, files(&["de b.md"]));
            assert_eq!(synced.received, files(&["de a 0.md", "de a 1.md"]));
            assert_eq!(head(&server), head(&b));
        } else {
            assert_eq!(result, Err(Stop::Error(GitError::Rejected)));
            assert_eq!(kept(&b, "de b.md"), "b");
        }
    }
}

#[test]
fn without_an_address_or_a_server_the_work_is_still_saved() {
    let sandbox = Sandbox::new();
    let git = sandbox.git(&sandbox.dir("a"));
    git.new_repository().unwrap();
    git.set_identity("Ana", "ana@exemplo.org").unwrap();
    write(&git, "n.md", b"1\n");
    let (result, steps) = watched(&git, |_| {});
    assert_eq!(result, Ok(synced(&["n.md"], &[], &[])));
    assert_eq!(steps, [Step::Saving]);

    // A pasta que fazia o papel do servidor sumiu.
    let server = server(&sandbox);
    git.set_remote(server.root.to_str().unwrap()).unwrap();
    fs::remove_dir_all(&server.root).unwrap();
    let (result, _) = watched(&git, |_| {});
    assert_eq!(result, Err(Stop::Error(GitError::Offline)));

    // Ninguém escuta nessa porta.
    git.set_remote("https://127.0.0.1:1/n.git").unwrap();
    write(&git, "n.md", b"2\n");
    let (result, _) = watched(&git, |_| {});
    assert_eq!(result, Err(Stop::Error(GitError::Offline)));
    assert_eq!(kept(&git, "n.md"), "2");
}

#[test]
fn what_was_staged_outside_the_vault_stays_staged_and_out() {
    let sandbox = Sandbox::new();
    let server = server(&sandbox);
    let mut git = configured(sandbox.repository("maior"), &server);
    write(&git, "fora/f.txt", b"1\n");
    write(&git, "notas/n.md", b"1\n");
    commit(&git);
    git.prefix = "notas/".to_owned();
    sync(&git);
    let other = sandbox.git(&sandbox.dir("copia"));
    run(
        &other,
        &["clone", "--quiet", server.root.to_str().unwrap(), "."],
    );
    let other = configured(other, &server);

    write(&git, "fora/f.txt", b"2\n");
    run(&git, &["add", "fora/f.txt"]);
    write(&git, "notas/n.md", b"2\n");
    write(&other, "notas/de la.md", b"x\n");
    sync(&other);
    let result = sync(&git);
    // Na outra cópia o vault é o repositório inteiro.
    assert_eq!(result, synced(&["n.md"], &["de la.md"], &["n.md"]));
    let staged = ["diff", "--cached", "--name-only"];
    assert_eq!(asked(&git, &staged), "fora/f.txt");
    assert_eq!(kept(&git, "fora/f.txt"), "1");

    // Uma mudança de fora que impede a junção vira aviso, sem outra tentativa.
    write(&other, "fora/f.txt", b"3\n");
    sync(&other);
    let (result, steps) = watched(&git, |_| {});
    let blocked = GitError::Blocked(vec!["fora/f.txt".to_owned()]);
    assert_eq!(result, Err(Stop::Error(blocked)));
    assert_eq!(count(&steps, receiving), 1);
    assert_eq!(read(&git, "fora/f.txt"), "2\n");
}

#[test]
fn another_history_is_joined_only_when_accepted() {
    let sandbox = Sandbox::new();
    let server = server(&sandbox);
    let a = computer(&sandbox, "a", &server);
    write(&a, "de a.md", b"a\n");
    sync(&a);
    let b = computer(&sandbox, "b", &server);
    write(&b, "de b.md", b"b\n");

    let (result, _) = watched(&b, |_| {});
    assert_eq!(result, Err(Stop::OtherHistory));
    assert!(!b.root.join("de a.md").exists());
    assert_eq!(head(&server), head(&a));

    let result = b.sync(Mode::JoinHistories, &mut |_| {}).unwrap();
    assert_eq!(result, synced(&[], &["de a.md"], &["de b.md"]));
    assert_eq!(read(&b, "de a.md"), "a\n");
    assert_eq!(head(&server), head(&b));
}

#[test]
fn a_change_of_session_alone_is_nothing_to_save() {
    let sandbox = Sandbox::new();
    let (_, a, _) = pair(&sandbox, &[("n.md", "1\n")]);
    let before = head(&a);
    write(&a, ".scriba/session.json", b"{}");
    assert_eq!(sync(&a), Synced::default());
    assert_eq!(head(&a), before);
}

#[test]
fn every_note_of_a_vault_deep_in_the_repository_is_saved() {
    let sandbox = Sandbox::new();
    let vaults = [
        "notas/",
        "Minhas anotações/",
        "Minhas notas/Trabalho/",
        ".casa/[v] ção/",
        "a/b/c/d/e/f/g/h/",
    ];
    for (at, prefix) in vaults.into_iter().enumerate() {
        let mut git = sandbox.repository(&format!("v{at}"));
        git.set_identity("Ana", "ana@exemplo.org").unwrap();
        git.prefix = prefix.to_owned();
        let notes = [
            "n.md",
            "p q/r/s.md",
            ".obsidian/c.json",
            ".scriba/config.json",
        ];
        for file in notes
            .iter()
            .chain(&[".scriba/session.json", ".scriba/graph/g.json"])
        {
            write(&git, &format!("{prefix}{file}"), b"x\n");
        }
        write(&git, "fora.md", b"x\n");
        assert_eq!(sync(&git).saved, files(&notes), "{prefix}");
        let kept = asked(&git, &["ls-tree", "-r", "-z", "--name-only", "HEAD"]);
        assert_eq!(kept.trim_end_matches('\0').split('\0').count(), notes.len());
        assert_eq!(sync(&git), Synced::default(), "{prefix}");
    }
}

#[test]
fn a_tracked_session_is_never_replaced_by_the_other_side() {
    let sandbox = Sandbox::new();
    let server = server(&sandbox);
    let a = computer(&sandbox, "a", &server);
    write(&a, "n.md", b"1\n");
    write(&a, ".scriba/session.json", b"base\n");
    // Outra ferramenta a guardou.
    commit(&a);
    sync(&a);
    let b = sandbox.git(&sandbox.dir("b"));
    run(
        &b,
        &["clone", "--quiet", server.root.to_str().unwrap(), "."],
    );
    let b = configured(b, &server);

    write(&a, ".scriba/session.json", b"de a\n");
    write(&a, "de a.md", b"a\n");
    commit(&a);
    sync(&a);
    write(&b, ".scriba/session.json", b"de b\n");
    commit(&b);
    write(&b, ".scriba/session.json", b"aberta em b\n");
    assert_eq!(sync(&b).received, files(&["de a.md"]));
    assert_eq!(read(&b, ".scriba/session.json"), "aberta em b\n");
    assert_eq!(kept(&b, ".scriba/session.json"), "de b");
    idle(&server, &[&a, &b]);

    // Uma nota de quem juntou leva a junção, e o outro lado não a devolve.
    write(&b, "de b.md", b"b\n");
    let note = ["de b.md"];
    assert_eq!(sync(&b), synced(&note, &[], &note));
    assert_eq!(sync(&a), synced(&[], &note, &[]));
    idle(&server, &[&a, &b]);
}

#[test]
fn a_session_added_by_the_other_side_is_not_written_here() {
    let sandbox = Sandbox::new();
    let (server, a, b) = pair(&sandbox, &[("n.md", "1\n")]);
    let c = computer(&sandbox, "c", &server);
    sync(&c);
    write(&a, ".scriba/session.json", b"de a\n");
    write(&a, "de a.md", b"a\n");
    commit(&a);
    sync(&a);

    write(&b, ".scriba/session.json", b"de b\n");
    for git in [&b, &c] {
        assert_eq!(sync(git).received, files(&["de a.md"]));
    }
    assert_eq!(read(&b, ".scriba/session.json"), "de b\n");
    assert!(!c.root.join(".scriba/session.json").exists());
    idle(&server, &[&a, &b, &c]);
}

#[test]
fn a_note_changed_meanwhile_is_saved_and_joined_again() {
    let sandbox = Sandbox::new();
    let base = "1\n\n\n\n\n2\n";
    let (_, a, b) = pair(&sandbox, &[("n.md", base)]);
    // Guardar de lado e devolver é o que o Scriba não deixa o Git fazer.
    run(&b, &["config", "merge.autoStash", "true"]);
    write(&a, "n.md", b"um\n\n\n\n\n2\n");
    sync(&a);
    let append = |line: &str| {
        let text = read(&b, "n.md") + line;
        write(&b, "n.md", text.as_bytes());
    };

    // Uma vez só: a segunda tentativa junta.
    let mut once = Some("3\n");
    let (result, steps) = watched(&b, |step| {
        if receiving(&step)
            && let Some(line) = once.take()
        {
            append(line);
        }
    });
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(count(&steps, receiving), 2);
    assert_eq!(read(&b, "n.md"), "um\n\n\n\n\n2\n3\n");

    write(&a, "n.md", b"outra\n\n\n\n\n2\n");
    sync(&a);
    // Sem receber o `3` antes, os dois teriam mudado o fim da nota.
    let (result, steps) = watched(&b, |step| {
        if receiving(&step) {
            append("mais\n");
        }
    });
    let blocked = GitError::Blocked(vec!["n.md".to_owned()]);
    assert_eq!(result, Err(Stop::Error(blocked)));
    assert_eq!(count(&steps, receiving), 3);
    assert_eq!(read(&b, "n.md"), "um\n\n\n\n\n2\n3\nmais\nmais\nmais\n");
}

#[test]
fn an_ignored_note_is_not_overwritten() {
    let sandbox = Sandbox::new();
    let (_, a, b) = pair(&sandbox, &[("n.md", "1\n")]);
    fs::write(b.root.join(".git/info/exclude"), "minha.md\n").unwrap();
    write(&b, "minha.md", b"de b\n");
    write(&a, "minha.md", b"de a\n");
    sync(&a);
    let (result, _) = watched(&b, |_| {});
    let blocked = GitError::Blocked(vec!["minha.md".to_owned()]);
    assert_eq!(result, Err(Stop::Error(blocked)));
    assert_eq!(read(&b, "minha.md"), "de b\n");
}

#[test]
fn time_records_add_up_and_settings_stay_as_here() {
    let sandbox = Sandbox::new();
    let log = ".scriba/time/2026-12.md";
    let config = ".scriba/config.json";
    let base = [(log, "l1\nl2\n"), (config, "{\n  \"a\": 1\n}\n")];
    let (_, a, b) = pair(&sandbox, &base);
    write(&a, log, b"l1\nl2\nde a\n");
    write(&a, config, b"{\n  \"a\": 2\n}\n");
    write(&b, log, b"l1\nl2\nde b\n");
    write(&b, config, b"{\n  \"a\": 3\n}\n");
    sync(&a);
    assert_eq!(sync(&b).received, files(&[log]));
    let joined = read(&b, log);
    assert!(
        joined.contains("de a\n") && joined.contains("de b\n"),
        "{joined}"
    );
    assert_eq!(read(&b, config), "{\n  \"a\": 3\n}\n");
    sync(&a);
    assert_eq!(read(&a, config), "{\n  \"a\": 3\n}\n");
}

#[test]
fn a_hook_that_fails_says_why() {
    let sandbox = Sandbox::new();
    let (_, a, _) = pair(&sandbox, &[("n.md", "1\n")]);
    let before = head(&a);
    hook(&a, "pre-commit", "echo 'hoje nao' >&2\nexit 1");
    write(&a, "n.md", b"2\n");
    let (result, _) = watched(&a, |_| {});
    let Err(Stop::Error(GitError::Other { message, .. })) = result else {
        panic!("{result:?}");
    };
    assert!(message.contains("hoje nao"), "{message}");
    assert_eq!(head(&a), before);
}

#[test]
fn on_its_own_no_password_window_is_allowed() {
    let sandbox = Sandbox::new();
    let (_, a, _) = pair(&sandbox, &[("n.md", "1\n")]);
    let seen = "echo \"$GCM_INTERACTIVE|${GIT_ASKPASS-unset}|${SSH_ASKPASS-unset}\" > visto";
    hook(&a, "pre-push", seen);
    write(&a, "n.md", b"2\n");
    a.sync(Mode::Automatic, &mut |_| {}).unwrap();
    assert_eq!(read(&a, "visto"), "never||\n");
}

#[test]
fn a_cancelled_sync_saves_here_and_leaves_the_network() {
    let sandbox = Sandbox::new();
    let (server, a, _) = pair(&sandbox, &[("um.md", "1\n")]);
    let (before, remote) = (head(&a), head(&server));
    write(&a, "um.md", b"2\n");
    a.cancel.store(true, std::sync::atomic::Ordering::Relaxed);

    let result = a.sync(Mode::Asked, &mut |_| {});
    assert_eq!(result, Err(Stop::Error(GitError::Cancelled)));
    assert_ne!(head(&a), before);
    assert_eq!(head(&server), remote);
}
