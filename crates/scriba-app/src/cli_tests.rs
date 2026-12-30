use std::fs;
use std::path::{Path, PathBuf};

use super::*;

fn known() -> KnownVaults {
    KnownVaults {
        recent: vec!["/v/Notas".into(), "/v/Trabalho".into()],
        last: Some("/v/Trabalho".into()),
    }
}

fn run(args: &[&str]) -> Result<Invocation, CliError> {
    parse(args.iter().map(OsString::from), Path::new("/cwd"), &known())
}

fn external(args: &[&str]) -> External {
    match run(args) {
        Ok(Invocation::Launch(Some(Request::Run(external)))) => external,
        other => panic!("esperava um pedido, veio {other:?}"),
    }
}

fn usage(args: &[&str]) -> Usage {
    match run(args) {
        Err(CliError::Usage(usage)) => usage,
        other => panic!("esperava erro de uso, veio {other:?}"),
    }
}

fn text(value: &str) -> String {
    value.to_owned()
}

#[test]
fn open_with_all_options() {
    let got = external(&["open", "Atlas", "--vault", "Notas", "--create"]);
    assert_eq!(got.vault, PathBuf::from("/v/Notas"));
    assert!(!got.from_link);
    let action = Action::Open {
        target: text("Atlas"),
        create: true,
        line: None,
    };
    assert_eq!(got.action, action);
}

#[test]
fn new_with_all_options() {
    let got = external(&["new", "Ideia", "--content", "# oi", "--vault", "Notas"]);
    let action = Action::New {
        name: text("Ideia"),
        content: text("# oi"),
    };
    assert_eq!((got.vault, got.action), (PathBuf::from("/v/Notas"), action));
}

#[test]
fn task_add_with_all_options() {
    let args = [
        "task",
        "add",
        "pagar",
        "--note",
        "Diária",
        "--due",
        "2026-12-20",
        "--vault",
        "Notas",
    ];
    let got = external(&args);
    let action = Action::Task {
        text: text("pagar"),
        note: Some(text("Diária")),
        due: Some(text("2026-12-20")),
    };
    assert_eq!((got.vault, got.action), (PathBuf::from("/v/Notas"), action));
}

#[test]
fn missing_arguments_are_usage_errors() {
    assert_eq!(usage(&["open"]), Usage::Missing("name"));
    assert_eq!(usage(&["new", "--vault", "Notas"]), Usage::Missing("name"));
    assert_eq!(usage(&["task", "add"]), Usage::Missing("text"));
    assert_eq!(
        usage(&["open", "a", "--vault"]),
        Usage::MissingValue(text("--vault"))
    );
    assert_eq!(usage(&["open", "a", "b"]), Usage::Unexpected(text("b")));
}

#[test]
fn task_needs_add() {
    assert_eq!(usage(&["task"]), Usage::TaskNeedsAdd);
    assert_eq!(usage(&["task", "pagar"]), Usage::TaskNeedsAdd);
}

#[test]
fn files_named_like_subcommands_open_as_paths() {
    let open = Invocation::Launch(Some(Request::Open(Path::new("/cwd").join("./open"))));
    assert_eq!(run(&["./open"]), Ok(open));
    let bare = Invocation::Launch(Some(Request::Open(Path::new("/cwd").join("open"))));
    assert_eq!(run(&["--", "open"]), Ok(bare));
}

#[test]
fn double_dash_ends_the_options() {
    let got = external(&["new", "--", "--nota"]);
    assert_eq!(
        got.action,
        Action::New {
            name: text("--nota"),
            content: text("")
        }
    );
    assert_eq!(
        usage(&["new", "--", "a", "--content"]),
        Usage::Unexpected(text("--content"))
    );
}

#[test]
fn unknown_options() {
    assert_eq!(
        usage(&["open", "a", "--x"]),
        Usage::UnknownOption(text("--x"))
    );
    assert_eq!(
        usage(&["new", "a", "--create"]),
        Usage::UnknownOption(text("--create"))
    );
    let path = Invocation::Launch(Some(Request::Open(Path::new("/cwd").join("a.md"))));
    assert_eq!(run(&["--x", "a.md"]), Ok(path));
    assert_eq!(run(&[]), Ok(Invocation::Launch(None)));
}

#[test]
fn invalid_due_is_refused() {
    for due in ["amanhã", "2026-13-01", "2026-1-1", "20261201"] {
        let got = run(&["task", "add", "x", "--due", due]);
        assert_eq!(got, Err(CliError::InvalidDue(text(due))), "{due}");
    }
    assert_eq!(CliError::InvalidDue(text("x")).exit_code(), EXIT_USAGE);
}

#[test]
fn help_and_version() {
    crate::i18n::add(crate::LOCALES);
    assert_eq!(run(&["--help"]), Ok(Invocation::Help));
    assert_eq!(run(&["open", "--version"]), Ok(Invocation::Version));
    assert!(version().starts_with("scriba "));
    assert!(help().contains("scriba open"));
}

#[test]
fn vault_by_name_path_and_last() {
    assert_eq!(
        external(&["open", "a", "--vault", "Notas"]).vault,
        PathBuf::from("/v/Notas")
    );
    assert_eq!(external(&["open", "a"]).vault, PathBuf::from("/v/Trabalho"));
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("pasta")).unwrap();
    let args = ["open", "a", "--vault", "pasta"];
    let got = parse(args.iter().map(OsString::from), dir.path(), &known());
    let Ok(Invocation::Launch(Some(Request::Run(got)))) = got else {
        panic!("sem pedido");
    };
    assert_eq!(got.vault, dir.path().join("pasta"));
}

#[test]
fn unknown_vault_lists_the_known_ones() {
    crate::i18n::add(crate::LOCALES);
    let error = run(&["open", "a", "--vault", "Outro"]).unwrap_err();
    let known = vec![text("Notas"), text("Trabalho")];
    assert_eq!(
        error,
        CliError::UnknownVault {
            name: Some(text("Outro")),
            known
        }
    );
    assert!(error.message().contains("Notas, Trabalho"));
    assert_eq!(error.exit_code(), EXIT_ERROR);
    let none = parse(
        ["open", "a"].map(OsString::from),
        Path::new("/cwd"),
        &KnownVaults::default(),
    );
    assert!(matches!(
        none,
        Err(CliError::UnknownVault { name: None, .. })
    ));
}

#[test]
fn valid_link_runs_by_vault_name() {
    let got = external(&["scriba://open?vault=Notas&file=Projeto%20Atlas"]);
    assert!(got.from_link);
    assert_eq!(got.vault, PathBuf::from("/v/Notas"));
    assert_eq!(
        got.action,
        Action::Open {
            target: text("Projeto Atlas"),
            create: false,
            line: None
        }
    );
}

#[test]
fn bad_links_only_activate() {
    let activate = Ok(Invocation::Launch(Some(Request::Activate)));
    assert_eq!(run(&["scriba://open?vault=/v/Notas&file=a"]), activate);
    assert_eq!(run(&["scriba://open?vault=Outro&file=a"]), activate);
    assert_eq!(run(&["scriba://open?vault=Notas&file=../a"]), activate);
    assert_eq!(
        run(&["scriba://task?vault=Notas&text=x&due=hoje"]),
        activate
    );
}

#[cfg(target_os = "linux")]
#[test]
fn file_uri_becomes_a_path() {
    let got = run(&["file:///home/ana/Minhas%20notas/a.md"]);
    let path = PathBuf::from("/home/ana/Minhas notas/a.md");
    assert_eq!(got, Ok(Invocation::Launch(Some(Request::Open(path)))));
}

fn open_request(vault: &Path, target: &str, create: bool) -> Request {
    Request::Run(External {
        vault: vault.to_owned(),
        action: Action::Open {
            target: text(target),
            create,
            line: None,
        },
        from_link: false,
    })
}

/// Todos os plugins ligados.
fn all(_: &str) -> bool {
    true
}

#[test]
fn precheck_confirms_vault_and_note() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("Atlas.md"), "x").unwrap();
    assert_eq!(
        precheck(&open_request(dir.path(), "atlas", false), all),
        Ok(())
    );
    let absent = precheck(&open_request(dir.path(), "Nada", false), all);
    assert_eq!(absent, Err(CliError::NoteNotFound(text("Nada"))));
    assert_eq!(
        precheck(&open_request(dir.path(), "Nada", true), all),
        Ok(())
    );
    let gone = dir.path().join("sumiu");
    assert_eq!(
        precheck(&open_request(&gone, "a", true), all),
        Err(CliError::VaultMissing(gone))
    );
    assert_eq!(precheck(&Request::Activate, all), Ok(()));
}

#[test]
fn too_large_is_an_error_with_a_real_message() {
    crate::i18n::add(crate::LOCALES);
    assert_eq!(CliError::TooLarge.exit_code(), EXIT_ERROR);
    assert!(!CliError::TooLarge.message().starts_with("cli."));
}

#[test]
fn mcp_subcommand_with_and_without_vault() {
    assert_eq!(run(&["mcp"]), Ok(Invocation::Mcp { vault: None }));
    let fixed = Some("X".to_owned());
    assert_eq!(
        run(&["mcp", "--vault", "X"]),
        Ok(Invocation::Mcp { vault: fixed })
    );
}

#[test]
fn mcp_rejects_unknown_options_and_dot_slash_mcp_is_a_file() {
    assert_eq!(usage(&["mcp", "--x"]), Usage::UnknownOption(text("--x")));
    assert!(matches!(
        run(&["./mcp"]),
        Ok(Invocation::Launch(Some(Request::Open(_))))
    ));
}

#[test]
fn task_add_is_refused_without_the_plugins_it_uses() {
    crate::i18n::add(crate::LOCALES);
    let dir = tempfile::tempdir().unwrap();
    let request = Request::Run(External {
        vault: dir.path().to_path_buf(),
        action: Action::Task {
            text: "x".to_owned(),
            note: None,
            due: None,
        },
        from_link: false,
    });
    assert_eq!(precheck(&request, all), Ok(()));
    let cases = [
        ("tasks", CliError::TaskOff, "external.task_off"),
        ("daily", CliError::TaskNeedsNote, "external.task_needs_note"),
    ];
    for (off, error, key) in cases {
        assert_eq!(precheck(&request, |id| id != off), Err(error.clone()));
        assert_eq!(error.exit_code(), EXIT_ERROR);
        assert_ne!(error.message(), key);
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn plugin_check_takes_a_folder() {
    let got = run(&["plugin", "check", "meu-plugin"]);
    let folder = PathBuf::from("/cwd").join("meu-plugin");
    assert_eq!(got, Ok(Invocation::CheckPlugin(folder)));
    assert_eq!(usage(&["plugin"]), Usage::PluginNeedsCheck);
    assert_eq!(usage(&["plugin", "install", "x"]), Usage::PluginNeedsCheck);
    assert_eq!(usage(&["plugin", "check"]), Usage::Missing("folder"));
    assert_eq!(
        usage(&["plugin", "check", "a", "b"]),
        Usage::Unexpected(text("b"))
    );
}
