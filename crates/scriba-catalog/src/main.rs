//! O que o CI do repositório `scriba-plugins` chama:
//!
//! ```text
//! next  --repo <pasta> [--published <index.signed> --key <chave.txt>]
//!       o próximo plugin a compilar, em linhas para o GITHUB_OUTPUT
//! index --repo <pasta> --out <pasta> [--published ... --key ...] [--id <id> --built <pasta>]
//!       grava o pacote compilado e o rascunho do índice
//! sign  --out <pasta> --key <chave.txt>
//!       troca o rascunho por index.signed, com SCRIBA_CATALOG_KEY
//! ```
//!
//! Sem `--published`, o catálogo começa do zero.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use jiff::Timestamp;
use scriba_catalog::{Draft, Listings, sign};
use scriba_core::update::PublicKey;
use scriba_core::update::sign::SecretKey;

const VARIABLE: &str = "SCRIBA_CATALOG_KEY";
const DRAFT: &str = "draft.json";
const NAMES: [&str; 6] = ["--repo", "--out", "--published", "--key", "--id", "--built"];

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("scriba-catalog: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    let (command, args) = args.split_first().ok_or("falta o comando")?;
    let paths = Paths::read(args)?;
    match command.as_str() {
        "next" => next(&paths),
        "index" => index(&paths),
        "sign" => sign_draft(&paths),
        other => Err(format!("comando desconhecido: {other}")),
    }
}

struct Paths(BTreeMap<String, PathBuf>);

impl Paths {
    fn read(args: &[String]) -> Result<Self, String> {
        let mut paths = BTreeMap::new();
        for pair in args.chunks(2) {
            match pair {
                [name, path] if NAMES.contains(&name.as_str()) => {
                    paths.insert(name.clone(), path.into());
                }
                _ => return Err(format!("argumento inesperado: {}", pair.join(" "))),
            }
        }
        Ok(Self(paths))
    }

    fn get(&self, name: &str) -> Result<&Path, String> {
        let path = self.0.get(name).ok_or_else(|| format!("falta {name}"))?;
        Ok(path)
    }

    fn key(&self) -> Result<PublicKey, String> {
        let path = self.get("--key")?;
        let text = String::from_utf8_lossy(&read(path)?).into_owned();
        let key = PublicKey::from_config(&text).map_err(|error| error.to_string())?;
        key.ok_or_else(|| "a chave pública ainda é o texto provisório".into())
    }

    fn published(&self) -> Result<Draft, String> {
        match self.0.get("--published") {
            Some(path) => Draft::published(&read(path)?, &self.key()?),
            None => Ok(Draft::default()),
        }
    }
}

fn next(paths: &Paths) -> Result<(), String> {
    let listings = Listings::read(paths.get("--repo")?)?;
    let Some(next) = paths.published()?.next(&listings) else {
        return Ok(());
    };
    println!("id={}", next.id);
    println!("repository={}", next.source.repository);
    println!("commit={}", next.source.commit);
    println!("folder={}", next.source.folder);
    println!("review={}", next.review);
    println!("permissions={}", next.permissions.unwrap_or_default());
    println!("more={}", next.more);
    Ok(())
}

fn index(paths: &Paths) -> Result<(), String> {
    let listings = Listings::read(paths.get("--repo")?)?;
    let out = paths.get("--out")?;
    let built = match paths.0.get("--id") {
        Some(id) => Some((&*id.to_string_lossy(), paths.get("--built")?)),
        None => None,
    };
    let draft = paths.published()?.update(&listings, built, out)?;
    let text = serde_json::to_vec(&draft).map_err(|error| error.to_string())?;
    write(&out.join(DRAFT), &text)
}

fn sign_draft(paths: &Paths) -> Result<(), String> {
    let out = paths.get("--out")?;
    let secret = std::env::var(VARIABLE).unwrap_or_default();
    let secret = SecretKey::from_hex(&secret);
    let secret = secret.map_err(|_| format!("{VARIABLE} não traz uma chave privada"))?;
    // Um índice que nenhum Scriba aceita não chega a existir.
    if secret.public() != paths.key()? {
        return Err(format!("{VARIABLE} não é o par da chave pública"));
    }
    let draft = out.join(DRAFT);
    let read = serde_json::from_slice(&read(&draft)?).map_err(|error| error.to_string())?;
    let signed = sign(&read, &secret, Timestamp::now())?;
    write(&out.join("index.signed"), signed.as_bytes())?;
    std::fs::remove_file(&draft).map_err(|error| failed(&draft, &error))
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|error| failed(path, &error))
}

fn write(path: &Path, content: &[u8]) -> Result<(), String> {
    std::fs::write(path, content).map_err(|error| failed(path, &error))
}

fn failed(path: &Path, error: &std::io::Error) -> String {
    format!("{}: {error}", path.display())
}
