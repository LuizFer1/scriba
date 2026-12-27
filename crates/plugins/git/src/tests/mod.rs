//! Os testes só chamam o `git` dentro de uma pasta temporária, com a
//! configuração vazia: não dependem da máquina nem alcançam o repositório do
//! Scriba.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::Duration;

use tempfile::TempDir;

mod conflict;
mod create;
mod diff;
mod hostile;
mod join;
mod renamed;
mod status;
mod sync;

use crate::error::without_secrets;
use crate::find::{program, supported};
use crate::testing::isolated;
use crate::{Git, GitError, Limits, Operation, has_repository};

struct Sandbox(TempDir);

impl Sandbox {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("gitconfig"), "").unwrap();
        Self(dir)
    }

    fn dir(&self, relative: &str) -> PathBuf {
        let dir = self.0.path().join(relative);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn git(&self, vault: &Path) -> Git {
        isolated(vault, self.0.path())
    }

    fn repository(&self, relative: &str) -> Git {
        let git = self.git(&self.dir(relative));
        git.run(["init", "--quiet", "-b", "main"], Limits::LOCAL)
            .unwrap();
        git
    }
}

fn same_folder(a: &Path, b: &Path) -> bool {
    a.canonicalize().unwrap() == b.canonicalize().unwrap()
}

#[test]
fn old_versions_are_refused() {
    let version = |text: &str| supported(text.as_bytes());
    for old in ["2.37.9", "2.25.1", "1.9.5"] {
        let found = version(&format!("git version {old}\n"));
        assert_eq!(found, Err(GitError::TooOld(old.to_owned())));
    }
    for good in ["2.38.0", "2.53.0.windows.2", "3.0.0"] {
        let found = version(&format!("git version {good}\n"));
        assert_eq!(found, Ok(good.to_owned()));
    }
    let apple = version("git version 2.39.3 (Apple Git-146)\n");
    assert_eq!(apple, Ok("2.39.3".to_owned()));
    assert!(matches!(
        version("outra coisa"),
        Err(GitError::Other { .. })
    ));
}

#[test]
fn a_repository_is_seen_without_running_anything() {
    let sandbox = Sandbox::new();
    let vault = sandbox.dir("repo/notas");
    assert!(!has_repository(&vault));
    // Um `.git` vazio não é um repositório para o `git`, mas já pede autorização.
    sandbox.dir("repo/.git");
    assert!(has_repository(&vault));
    let linked = sandbox.dir("arvore");
    fs::write(linked.join(".git"), "gitdir: ../outro").unwrap();
    assert!(has_repository(&linked));
}

#[test]
fn the_vault_is_found_inside_its_repository() {
    let sandbox = Sandbox::new();
    for (repository, inside, prefix) in [
        ("raiz", "", ""),
        ("maior", "notas", "notas/"),
        (
            "Meu repositório",
            "Anotações e ideias/ção",
            "Anotações e ideias/ção/",
        ),
    ] {
        let root = sandbox.repository(repository).root;
        let vault = sandbox.dir(&format!("{repository}/{inside}"));
        let found = sandbox.git(&vault).locate().unwrap();
        assert!(same_folder(&found.git.root, &root), "{:?}", found.git.root);
        assert_eq!(found.git.prefix, prefix);
        assert!(!found.version.is_empty());
    }
}

#[test]
fn a_vault_without_a_repository_stays_as_it_is() {
    let sandbox = Sandbox::new();
    let vault = sandbox.dir("solto");
    let found = sandbox.git(&vault).locate().unwrap();
    assert_eq!(found.git.root, vault);
    assert_eq!(found.git.prefix, "");
}

#[test]
fn a_git_inside_the_vault_is_never_chosen() {
    let sandbox = Sandbox::new();
    let vault = sandbox.dir("vault");
    let tools = sandbox.dir("vault/ferramentas");
    let name = if cfg!(windows) { "git.exe" } else { "git" };
    fs::write(vault.join(name), "de outra pessoa").unwrap();
    fs::write(tools.join(name), "de outra pessoa").unwrap();

    let real = std::env::var_os("PATH").unwrap();
    let planted = [PathBuf::from("."), PathBuf::new(), vault.clone(), tools];
    let path = std::env::join_paths(planted.into_iter().chain(std::env::split_paths(&real)));
    let chosen = program(&path.unwrap(), &vault).unwrap();
    assert!(
        chosen.is_absolute() && !chosen.starts_with(&vault),
        "{chosen:?}"
    );
    // Se fosse o do vault, a versão não seria lida.
    let mut git = sandbox.git(&vault);
    git.program = chosen;
    assert!(git.locate().is_ok());
}

#[test]
fn inherited_variables_do_not_move_the_command() {
    let sandbox = Sandbox::new();
    let other = sandbox.repository("outro").root;
    let mut git = sandbox.repository("certo");
    for name in ["GIT_DIR", "GIT_COMMON_DIR", "GIT_OBJECT_DIRECTORY"] {
        git.env.push((name, other.join(".git")));
    }
    git.env.push(("GIT_WORK_TREE", other));
    let output = git
        .run(["rev-parse", "--show-toplevel"], Limits::READ)
        .unwrap();
    let top = String::from_utf8(output.stdout).unwrap();
    assert!(same_folder(Path::new(top.trim()), &git.root), "{top}");
}

#[test]
fn an_operation_left_in_the_middle_is_busy() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    // Um repositório sem nenhum commit não está ocupado.
    assert_eq!(git.check_idle(), Ok(()));
    let dot = git.root.join(".git");
    for (mark, operation) in [
        ("MERGE_HEAD", Operation::Merge),
        ("CHERRY_PICK_HEAD", Operation::Merge),
        ("rebase-merge", Operation::Rebase),
        ("index.lock", Operation::IndexLock),
    ] {
        fs::write(dot.join(mark), "").unwrap();
        assert_eq!(git.check_idle(), Err(GitError::Busy(operation)), "{mark}");
        fs::remove_file(dot.join(mark)).unwrap();
    }
    let both = ["rebase-merge", "CHERRY_PICK_HEAD"].map(|mark| dot.join(mark));
    both.iter().for_each(|mark| fs::write(mark, "").unwrap());
    assert_eq!(git.check_idle(), Err(GitError::Busy(Operation::Rebase)));
    both.iter().for_each(|mark| fs::remove_file(mark).unwrap());
    fs::write(dot.join("HEAD"), format!("{}\n", "1".repeat(40))).unwrap();
    let detached = Err(GitError::Busy(Operation::Detached));
    assert_eq!(git.check_idle(), detached);
}

#[test]
fn a_password_in_an_address_never_reaches_the_error() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    let address = "https://ana:s3gr'edo@exemplo.org/notas.git";
    let args = ["remote", "get-url", address];
    let error = git.run(args, Limits::READ).unwrap_err();
    let GitError::Other { code, message } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(*code, Some(2));
    assert!(
        message.contains("https://…@exemplo.org/notas.git"),
        "{message}"
    );
    assert!(!format!("{error:?}").contains("edo@"), "{error:?}");
}

#[test]
fn only_the_password_leaves_an_address() {
    for (address, clean) in [
        (
            "https://ana:ab/cd@host/x.git': não",
            "https://…@host/x.git': não",
        ),
        ("https://ana:a@b@host:443/x", "https://…@host:443/x"),
        (
            "https://host:8443/@ana/x.git",
            "https://host:8443/@ana/x.git",
        ),
        (
            "https://host/a e ssh://ana@b/c",
            "https://host/a e ssh://…@b/c",
        ),
    ] {
        assert_eq!(without_secrets(address), clean);
    }
}

#[test]
fn failures_are_told_apart_by_the_message() {
    let read = |stderr: &str| GitError::from_exit(Some(1), stderr.as_bytes(), b"");
    assert_eq!(
        read("ssh: Could not resolve hostname exemplo.org\nfatal: Could not read"),
        GitError::Offline
    );
    assert_eq!(
        read("fatal: unable to access 'https://e/': Failed to connect to e port 443"),
        GitError::Offline
    );
    assert_eq!(
        read("ssh: connect to host e port 22: Operation timed out\nfatal: Could not read"),
        GitError::Offline
    );
    assert!(matches!(
        read("git@e: Permission denied (publickey).\nfatal: Could not read"),
        GitError::Denied(_)
    ));
    assert_eq!(
        read("fatal: Authentication failed for 'https://tok3n@exemplo.org/a'"),
        GitError::Denied("fatal: Authentication failed for 'https://…@exemplo.org/a'".into())
    );
    assert_eq!(read("*** Please tell me who you are."), GitError::Identity);
    assert_eq!(
        read(" ! [rejected]        main -> main (fetch first)"),
        GitError::Rejected
    );
    assert_eq!(
        read("fatal: Unable to create '/v/.git/index.lock': File exists."),
        GitError::Busy(Operation::IndexLock)
    );
    assert_eq!(
        read(
            "error: Your local changes to the following files would be overwritten by merge:\n\
             \tnotas/Lançamento.md\n\tb c.md\nPlease commit your changes.\nAborting"
        ),
        GitError::Blocked(vec!["notas/Lançamento.md".into(), "b c.md".into()])
    );
    assert_eq!(
        GitError::from_exit(Some(1), b"", b"nothing to commit\n"),
        GitError::Other {
            code: Some(1),
            message: "nothing to commit".into()
        }
    );
}

/// Um comando que demora, com um filho que escreve a cada segundo: o `sh` do
/// apelido é neto deste processo, como um gancho. O resultado, depois de ver que
/// o filho parou. Encerrar pode levar segundos numa máquina ocupada.
fn slow(git: &Git, limits: Limits) -> GitError {
    let alias = "alias.demora=!for i in $(seq 60); do echo >> vivo; sleep 1; done";
    let result = git.run(["-c", alias, "demora"], limits);
    let written = || fs::metadata(git.root.join("vivo")).unwrap().len();
    std::thread::sleep(Duration::from_secs(1));
    let ended = written();
    std::thread::sleep(Duration::from_secs(4));
    assert_eq!(written(), ended);
    result.unwrap_err()
}

#[test]
fn a_command_past_its_time_is_ended_with_its_children() {
    let sandbox = Sandbox::new();
    let git = sandbox.repository("repo");
    let limits = Limits {
        timeout: Duration::from_secs(3),
        ..Limits::LOCAL
    };
    assert_eq!(slow(&git, limits), GitError::Timeout);
}

#[test]
fn a_cancelled_network_command_is_ended_with_its_children() {
    let sandbox = Sandbox::new();
    let mut git = sandbox.repository("repo");
    git.cancellable = true;
    let cancel = git.cancel.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        cancel.store(true, Ordering::Relaxed);
    });
    assert_eq!(slow(&git, Limits::SLOW), GitError::Cancelled);
}
