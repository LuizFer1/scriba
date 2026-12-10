//! Assina os pacotes de um release com a mesma rotina que o aplicativo usa para
//! conferir. Compilado como o exemplo `scriba-sign` de `scriba-core`:
//!
//! ```text
//! cargo run -p scriba-core --example scriba-sign -- <comando>
//!
//!   keygen <arquivo>               cria a chave privada no arquivo e mostra a pública
//!   public                         mostra a pública de SCRIBA_SIGNING_KEY
//!   sign <pacote>...               grava <pacote>.sig com SCRIBA_SIGNING_KEY
//!   verify <chave.txt> <pacote>... confere cada <pacote>.sig com a chave pública
//! ```

use std::fs::{File, OpenOptions};
use std::io::Write as _;
use std::path::Path;
use std::process::ExitCode;

use scriba_core::update::PublicKey;
use scriba_core::update::sign::SecretKey;

const VARIABLE: &str = "SCRIBA_SIGNING_KEY";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("scriba-sign: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(args: &[String]) -> Result<(), String> {
    match args.split_first() {
        Some((command, [file])) if command == "keygen" => keygen(Path::new(file)),
        Some((command, [])) if command == "public" => {
            println!("{}", secret()?.public().to_hex());
            Ok(())
        }
        Some((command, files)) if command == "sign" && !files.is_empty() => sign(files),
        Some((command, [key, files @ ..])) if command == "verify" && !files.is_empty() => {
            verify(Path::new(key), files)
        }
        _ => Err("uso: keygen <arquivo> | public | sign <pacote>... | \
                  verify <chave.txt> <pacote>..."
            .into()),
    }
}

fn secret() -> Result<SecretKey, String> {
    let text = std::env::var(VARIABLE)
        .ok()
        .filter(|text| !text.trim().is_empty())
        .ok_or_else(|| format!("a variável {VARIABLE} está vazia: nada foi assinado"))?;
    SecretKey::from_hex(&text).map_err(|_| format!("{VARIABLE} não é uma chave privada"))
}

fn keygen(file: &Path) -> Result<(), String> {
    let mut seed = [0; 32];
    getrandom::fill(&mut seed).map_err(|error| error.to_string())?;
    let key = SecretKey::from_seed(seed);
    let mut options = OpenOptions::new();
    // Nunca por cima de uma chave que já existe.
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(file)
        .and_then(|mut out| out.write_all(key.to_hex().as_bytes()))
        .map_err(|error| format!("{}: {error}", file.display()))?;
    println!("{}", key.public().to_hex());
    Ok(())
}

fn name(path: &str) -> Result<&str, String> {
    Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| format!("{path}: sem nome de arquivo"))
}

fn sign(files: &[String]) -> Result<(), String> {
    let key = secret()?;
    for path in files {
        let fail = |error: &dyn std::fmt::Display| format!("{path}: {error}");
        let package = File::open(path).map_err(|error| fail(&error))?;
        let signature = key
            .sign(name(path)?, package)
            .map_err(|error| fail(&error))?;
        std::fs::write(format!("{path}.sig"), signature).map_err(|error| fail(&error))?;
        println!("{path}.sig");
    }
    Ok(())
}

fn verify(key: &Path, files: &[String]) -> Result<(), String> {
    let text =
        std::fs::read_to_string(key).map_err(|error| format!("{}: {error}", key.display()))?;
    let key = PublicKey::from_config(&text)
        .map_err(|error| error.to_string())?
        .ok_or("a chave pública ainda é o texto provisório")?;
    for path in files {
        let fail = |error: &dyn std::fmt::Display| format!("{path}: {error}");
        let signature =
            std::fs::read_to_string(format!("{path}.sig")).map_err(|error| fail(&error))?;
        let package = File::open(path).map_err(|error| fail(&error))?;
        key.verify(name(path)?, package, &signature)
            .map_err(|error| fail(&error))?;
        println!("ok {path}");
    }
    Ok(())
}
