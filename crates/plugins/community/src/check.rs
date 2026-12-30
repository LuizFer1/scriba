//! Confere um plugin antes de instalar, e diz em palavras o que está errado.

use std::path::Path;

use scriba_community::{Failure, Package, PackageError, Problem, Surroundings, What};
use scriba_shell::commands::{is_valid_keys, strokes};
use scriba_shell::i18n::{language, t, tf};

/// As linguagens de bloco que o Scriba desenha, com plugin ligado ou não.
const OURS: [&str; 5] = ["query", "tasks", "base", "mermaid", "excalidraw"];

/// As que já estão em qualquer nota com código: um plugin que as desenhasse
/// receberia o que ninguém escreveu para ele.
const COMMON: [&str; 68] = [
    "bash",
    "bat",
    "batch",
    "c",
    "cmd",
    "conf",
    "console",
    "cpp",
    "cs",
    "csharp",
    "css",
    "csv",
    "dart",
    "dataview",
    "dataviewjs",
    "diff",
    "docker",
    "dockerfile",
    "env",
    "go",
    "graphql",
    "hcl",
    "html",
    "http",
    "ini",
    "java",
    "javascript",
    "js",
    "json",
    "jsonc",
    "jsx",
    "kotlin",
    "latex",
    "log",
    "lua",
    "make",
    "makefile",
    "markdown",
    "md",
    "nginx",
    "perl",
    "php",
    "plaintext",
    "powershell",
    "ps1",
    "py",
    "python",
    "r",
    "rb",
    "rs",
    "ruby",
    "rust",
    "scss",
    "sh",
    "shell",
    "sql",
    "svg",
    "swift",
    "terminal",
    "text",
    "toml",
    "ts",
    "tsx",
    "txt",
    "typescript",
    "xml",
    "yaml",
    "yml",
];

pub const AROUND: Surroundings = Surroundings {
    block_taken: |language| OURS.contains(&language) || COMMON.contains(&language),
    keys_valid: writes_nothing,
};

/// Se `keys` é um atalho que não rouba uma tecla de quem escreve: começa com
/// Ctrl, Alt ou uma tecla de função.
fn writes_nothing(keys: &str) -> bool {
    let first = strokes(keys).and_then(|strokes| strokes.into_iter().next());
    is_valid_keys(keys)
        && first.is_some_and(|first| {
            let function = first.key.strip_prefix('f').map(str::parse::<u8>);
            let held = first.modifiers.control || first.modifiers.alt;
            held || matches!(function, Some(Ok(1..=24)))
        })
}

/// `scriba plugin check <pasta>`: o que dizer a quem escreve o plugin.
pub fn check(folder: &Path) -> Result<String, String> {
    let package = Package::from_folder(folder, AROUND).map_err(|error| explain(&error))?;
    package.try_out().map_err(|error| explain(&error))?;
    let manifest = &package.manifest;
    let version = manifest.version.to_string();
    let name = manifest.name.get(language().code());
    let args = [("name", name), ("version", &version)];
    let ready = tf("community.check.ready", &args);
    let asked: Vec<_> = manifest
        .permissions
        .iter()
        .map(ToString::to_string)
        .collect();
    let asks = if asked.is_empty() {
        t("community.check.asks_nothing")
    } else {
        let args = [("permissions", asked.join(", "))];
        tf(
            "community.check.asks",
            &args.each_ref().map(|(name, list)| (*name, list.as_str())),
        )
    };
    Ok(format!("{ready}\n{asks}"))
}

/// Por que o pacote não serve.
pub fn explain(error: &PackageError) -> String {
    let (key, name, value) = match error {
        PackageError::Missing(file) => ("community.package.missing", "file", (*file).to_owned()),
        PackageError::TooLarge(file) => ("community.package.too_large", "file", (*file).to_owned()),
        PackageError::Manifest(why) => ("community.package.manifest", "error", why.clone()),
        PackageError::Io(why) => ("community.package.io", "error", why.to_string()),
        PackageError::Unfit(failure) => ("community.package.unfit", "error", reason(failure)),
        PackageError::Api(asked) => {
            let args = [("asked", asked.as_str()), ("ours", scriba_community::API)];
            return tf("community.package.api", &args).to_string();
        }
        PackageError::Problems(problems) => {
            let list: String = problems.iter().map(line).collect();
            return format!("{}{list}", t("community.package.problems"));
        }
    };
    tf(key, &[(name, &value)]).to_string()
}

fn line(problem: &Problem) -> String {
    let what = t(match problem.what {
        What::Missing => "community.problem.missing",
        What::Invalid => "community.problem.invalid",
        What::TooLong => "community.problem.too_long",
        What::Repeated => "community.problem.repeated",
        What::Taken => "community.problem.taken",
    });
    format!("\n  {}: {what}", problem.at)
}

fn reason(failure: &Failure) -> String {
    match failure {
        Failure::Unfit(why) | Failure::Crashed(why) => why.clone(),
        other => other.to_string(),
    }
}
