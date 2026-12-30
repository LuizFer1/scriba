//! Linha de comando (D-0.1.10): lê os argumentos e confere o pedido, sem GPUI.
//!
//! Saídas: 0 deu certo, 1 erro, 2 uso.

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use scriba_core::links::percent_decode;
use scriba_core::uri::{self, LinkAction};
use scriba_core::vault::Vault;

use crate::i18n::{t, tf};
use crate::single_instance::{Action, External, Request};

pub const EXIT_OK: i32 = 0;
pub const EXIT_ERROR: i32 = 1;
pub const EXIT_USAGE: i32 = 2;

const LINK_SCHEME: &str = "scriba://";

/// O que o processo deve fazer com a linha de comando.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Invocation {
    Help,
    Version,
    /// Servidor MCP por stdio, sem janela; `vault` é o `--vault` fixo.
    Mcp {
        vault: Option<String>,
    },
    /// Conferir o plugin da comunidade desta pasta.
    CheckPlugin(PathBuf),
    /// Abrir a janela, com o pedido que ela deve cumprir (se houver).
    Launch(Option<Request>),
}

/// Os vaults que o usuário já abriu, para `--vault` e para os links.
#[derive(Clone, Debug, Default)]
pub struct KnownVaults {
    pub recent: Vec<PathBuf>,
    pub last: Option<PathBuf>,
}

impl KnownVaults {
    fn by_name(&self, name: &str) -> Option<PathBuf> {
        let same = |path: &&PathBuf| path.file_name().is_some_and(|folder| folder == name);
        self.recent.iter().find(same).cloned()
    }

    fn names(&self) -> Vec<String> {
        let folder = |path: &PathBuf| path.file_name()?.to_str().map(str::to_owned);
        self.recent.iter().filter_map(folder).collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Usage {
    Missing(&'static str),
    MissingValue(String),
    UnknownOption(String),
    Unexpected(String),
    TaskNeedsAdd,
    PluginNeedsCheck,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CliError {
    Usage(Usage),
    InvalidDue(String),
    /// `name` é o pedido; `None` quando não havia `--vault` nem último vault.
    UnknownVault {
        name: Option<String>,
        known: Vec<String>,
    },
    VaultMissing(PathBuf),
    NoteNotFound(String),
    Lookup(String),
    /// `task add` com o plugin Tarefas desligado.
    TaskOff,
    TaskNeedsNote,
    /// `mcp` com o plugin Agentes de IA desligado.
    AgentsOff,
    /// O plugin conferido não está pronto; a mensagem já é a final.
    Plugin(String),
    /// O pedido passa do limite do canal entre instâncias.
    TooLarge,
}

impl CliError {
    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Usage(_) | Self::InvalidDue(_) => EXIT_USAGE,
            _ => EXIT_ERROR,
        }
    }

    /// A mensagem no idioma do aplicativo.
    pub fn message(&self) -> String {
        match self {
            Self::Usage(usage) => usage.message(),
            Self::InvalidDue(due) => tf("cli.error.invalid_due", &[("due", due)]).to_string(),
            Self::UnknownVault { name, known } => {
                let key = match name {
                    Some(_) => "cli.error.unknown_vault",
                    None => "cli.error.no_vault",
                };
                let list = known.join(", ");
                let args = [("name", name.as_deref().unwrap_or("")), ("known", &list)];
                tf(key, &args).to_string()
            }
            Self::VaultMissing(path) => {
                let path = path.display().to_string();
                tf("cli.error.vault_missing", &[("path", &path)]).to_string()
            }
            Self::NoteNotFound(note) => {
                tf("cli.error.note_not_found", &[("note", note)]).to_string()
            }
            Self::TaskOff => t("external.task_off").to_string(),
            Self::TaskNeedsNote => t("external.task_needs_note").to_string(),
            Self::TooLarge => t("cli.error.too_large").to_string(),
            Self::Plugin(why) => why.clone(),
            Self::AgentsOff => t("mcp.error.agents_off").to_string(),
            Self::Lookup(error) => tf("cli.error.lookup", &[("error", error)]).to_string(),
        }
    }
}

impl Usage {
    fn message(&self) -> String {
        let (key, arg) = match self {
            Self::Missing(what) => ("cli.error.missing", *what),
            Self::MissingValue(option) => ("cli.error.missing_value", option.as_str()),
            Self::UnknownOption(option) => ("cli.error.unknown_option", option.as_str()),
            Self::Unexpected(arg) => ("cli.error.unexpected", arg.as_str()),
            Self::TaskNeedsAdd => return t("cli.error.task_add").to_string(),
            Self::PluginNeedsCheck => return t("cli.error.plugin_check").to_string(),
        };
        tf(key, &[("arg", arg)]).to_string()
    }
}

/// O texto de `--help`.
pub fn help() -> String {
    t("cli.help").to_string()
}

/// O texto de `--version`.
pub fn version() -> String {
    format!("scriba {}", env!("CARGO_PKG_VERSION"))
}

/// Interpreta a linha de comando (sem o nome do programa).
pub fn parse(
    args: impl IntoIterator<Item = OsString>,
    cwd: &Path,
    known: &KnownVaults,
) -> Result<Invocation, CliError> {
    let args: Vec<String> = args
        .into_iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let before_dashes = args.iter().take_while(|arg| *arg != "--");
    match before_dashes
        .clone()
        .find(|arg| matches!(arg.as_str(), "--help" | "--version"))
    {
        Some(arg) if arg == "--help" => return Ok(Invocation::Help),
        Some(_) => return Ok(Invocation::Version),
        None => {}
    }
    if let Some(link) = args.iter().find(|arg| is_link(arg)) {
        return Ok(Invocation::Launch(Some(link_request(link, known))));
    }
    if args.first().map(String::as_str) == Some("mcp") {
        let scan = Scan::new(&args[1..], &[VAULT])?;
        if let Some(extra) = scan.positional.first() {
            return Err(CliError::Usage(Usage::Unexpected(extra.clone())));
        }
        return Ok(Invocation::Mcp {
            vault: scan.option("--vault"),
        });
    }
    if args.first().map(String::as_str) == Some("plugin") {
        if args.get(1).map(String::as_str) != Some("check") {
            return Err(CliError::Usage(Usage::PluginNeedsCheck));
        }
        let folder = Scan::new(&args[2..], &[])?.single("folder")?;
        return Ok(Invocation::CheckPlugin(cwd.join(folder)));
    }
    let request = match args.first().map(String::as_str) {
        Some(name @ ("open" | "new" | "task")) => Some(subcommand(name, &args[1..], cwd, known)?),
        _ => path_arg(&args).map(|path| Request::Open(cwd.join(local_path(path)))),
    };
    Ok(Invocation::Launch(request))
}

/// Confere, para a linha de comando, que o vault e a nota do `open` existem e
/// que os plugins ligados cumprem o `task add`: sem Diárias, falta dizer a nota.
pub fn precheck(request: &Request, on: impl Fn(&str) -> bool) -> Result<(), CliError> {
    let Request::Run(External { vault, action, .. }) = request else {
        return Ok(());
    };
    if let Action::Task { note, .. } = action {
        if !on("tasks") {
            return Err(CliError::TaskOff);
        }
        if note.is_none() && !on("daily") {
            return Err(CliError::TaskNeedsNote);
        }
    }
    let opened = Vault::open(vault).map_err(|_| CliError::VaultMissing(vault.clone()))?;
    match action {
        Action::Open {
            target,
            create: false,
            ..
        } => match opened.find_note(target, &[scriba_plugin_bases::EXTENSION]) {
            Ok(Some(_)) => Ok(()),
            Ok(None) => Err(CliError::NoteNotFound(target.clone())),
            Err(error) => Err(CliError::Lookup(error.to_string())),
        },
        _ => Ok(()),
    }
}

/// O primeiro argumento que não é opção; o que vem depois de `--` é sempre caminho.
fn path_arg(args: &[String]) -> Option<&String> {
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        if arg == "--" {
            return rest.next();
        }
        if !arg.starts_with("--") {
            return Some(arg);
        }
    }
    None
}

/// No Linux, um `file://` (de um gerenciador de arquivos) vira o caminho.
fn local_path(arg: &str) -> String {
    let uri = arg
        .strip_prefix("file://")
        .filter(|_| cfg!(target_os = "linux"));
    match uri {
        Some(rest) => percent_decode(rest.strip_prefix("localhost").unwrap_or(rest)),
        None => arg.to_owned(),
    }
}

fn is_link(arg: &str) -> bool {
    let head = arg.get(..LINK_SCHEME.len());
    head.is_some_and(|head| head.eq_ignore_ascii_case(LINK_SCHEME))
}

/// Um link inválido ou de vault desconhecido só traz a janela para a frente.
fn link_request(link: &str, known: &KnownVaults) -> Request {
    match from_link(link, known) {
        Ok(external) => Request::Run(external),
        Err(reason) => {
            eprintln!("scriba: {reason}");
            Request::Activate
        }
    }
}

fn from_link(link: &str, known: &KnownVaults) -> Result<External, String> {
    let request = uri::parse(link).map_err(|error| error.to_string())?;
    let vault = known
        .by_name(&request.vault)
        .ok_or_else(|| format!("unknown vault `{}`", request.vault))?;
    let action = match request.action {
        LinkAction::Open { file } => Action::Open {
            target: file.as_str().to_owned(),
            create: false,
            line: None,
        },
        LinkAction::New { name, content } => Action::New {
            name: name.as_str().to_owned(),
            content: content.unwrap_or_default(),
        },
        LinkAction::Task { text, note, due } => {
            if let Some(due) = &due {
                check_due(due).map_err(|_| format!("invalid date `{due}`"))?;
            }
            Action::Task {
                text,
                note: note.map(|note| note.as_str().to_owned()),
                due,
            }
        }
    };
    Ok(External {
        vault,
        action,
        from_link: true,
    })
}

/// Opção da gramática: nome e se leva valor.
struct Opt(&'static str, bool);

const VAULT: Opt = Opt("--vault", true);

/// Argumentos de um subcomando, já separados de suas opções.
#[derive(Default)]
struct Scan {
    positional: Vec<String>,
    options: HashMap<&'static str, String>,
}

impl Scan {
    fn new(args: &[String], spec: &[Opt]) -> Result<Self, CliError> {
        let mut scan = Self::default();
        let (mut rest, mut ended) = (args.iter(), false);
        while let Some(arg) = rest.next() {
            if ended || !arg.starts_with("--") {
                scan.positional.push(arg.clone());
            } else if arg == "--" {
                ended = true;
            } else {
                let opt = spec.iter().find(|opt| opt.0 == arg);
                let opt = opt.ok_or_else(|| CliError::Usage(Usage::UnknownOption(arg.clone())))?;
                let value = match opt.1 {
                    true => rest.next().cloned(),
                    false => Some(String::new()),
                };
                let value =
                    value.ok_or_else(|| CliError::Usage(Usage::MissingValue(arg.clone())))?;
                scan.options.insert(opt.0, value);
            }
        }
        Ok(scan)
    }

    /// O único argumento posicional, que não pode faltar nem sobrar.
    fn single(&self, what: &'static str) -> Result<String, CliError> {
        if let Some(extra) = self.positional.get(1) {
            return Err(CliError::Usage(Usage::Unexpected(extra.clone())));
        }
        match self.positional.first() {
            Some(arg) if !arg.is_empty() => Ok(arg.clone()),
            _ => Err(CliError::Usage(Usage::Missing(what))),
        }
    }

    fn option(&self, name: &str) -> Option<String> {
        self.options.get(name).cloned()
    }
}

fn subcommand(
    name: &str,
    args: &[String],
    cwd: &Path,
    known: &KnownVaults,
) -> Result<Request, CliError> {
    let action = match name {
        "open" => {
            let scan = Scan::new(args, &[VAULT, Opt("--create", false)])?;
            let action = Action::Open {
                target: scan.single("name")?,
                create: scan.options.contains_key("--create"),
                line: None,
            };
            (action, scan.option("--vault"))
        }
        "new" => {
            let scan = Scan::new(args, &[VAULT, Opt("--content", true)])?;
            let action = Action::New {
                name: scan.single("name")?,
                content: scan.option("--content").unwrap_or_default(),
            };
            (action, scan.option("--vault"))
        }
        _ => task(args)?,
    };
    let (action, vault) = action;
    Ok(Request::Run(External {
        vault: resolve_vault(vault.as_deref(), cwd, known)?,
        action,
        from_link: false,
    }))
}

/// `task add TEXTO [--note N] [--due DATA] [--vault V]`.
fn task(args: &[String]) -> Result<(Action, Option<String>), CliError> {
    if args.first().map(String::as_str) != Some("add") {
        return Err(CliError::Usage(Usage::TaskNeedsAdd));
    }
    let spec = [VAULT, Opt("--note", true), Opt("--due", true)];
    let scan = Scan::new(&args[1..], &spec)?;
    let due = scan.option("--due");
    if let Some(due) = &due {
        check_due(due)?;
    }
    let action = Action::Task {
        text: scan.single("text")?,
        note: scan.option("--note"),
        due,
    };
    Ok((action, scan.option("--vault")))
}

fn check_due(due: &str) -> Result<(), CliError> {
    let valid = due.len() == 10 && due.parse::<jiff::civil::Date>().is_ok();
    valid
        .then_some(())
        .ok_or_else(|| CliError::InvalidDue(due.to_owned()))
}

/// O vault pelo nome da pasta de um recente, por um caminho de pasta ou o último aberto.
fn resolve_vault(
    requested: Option<&str>,
    cwd: &Path,
    known: &KnownVaults,
) -> Result<PathBuf, CliError> {
    let found = match requested {
        Some(name) => known
            .by_name(name)
            .or_else(|| Some(cwd.join(name)).filter(|path| path.is_dir())),
        None => known.last.clone(),
    };
    found.ok_or_else(|| CliError::UnknownVault {
        name: requested.map(str::to_owned),
        known: known.names(),
    })
}

#[cfg(test)]
#[path = "cli_tests.rs"]
mod tests;
