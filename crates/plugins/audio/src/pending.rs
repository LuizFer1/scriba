//! As gravações que ainda não viraram nota: `<id>.wav` e, ao lado, `<id>.json`
//! dizendo para onde ia.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::wav::WavReader;

/// Onde o áudio entra quando a gravação acaba.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Target {
    pub vault: PathBuf,
    /// Caminho da nota dentro do vault.
    pub note: String,
    /// Posição do cursor quando a gravação começou.
    pub position: usize,
}

#[derive(Serialize, Deserialize)]
struct Meta {
    #[serde(flatten)]
    target: Target,
    started: SystemTime,
}

#[derive(Debug)]
pub struct Pending {
    pub wav: PathBuf,
    /// `None` se o `.json` sumiu ou não pode ser lido.
    pub target: Option<Target>,
    /// Sem o `.json`, a data do próprio arquivo.
    pub started: SystemTime,
    pub duration: Duration,
    /// Tem o som do computador no segundo canal.
    pub meeting: bool,
}

/// Cria em `dir` os arquivos de uma gravação nova e devolve o WAV, vazio.
pub fn create(dir: &Path, target: Target, started: SystemTime) -> io::Result<(PathBuf, File)> {
    fs::create_dir_all(dir)?;
    let since = started.duration_since(UNIX_EPOCH).unwrap_or_default();
    let (path, file) = new_file(dir, since.as_millis())?;
    let meta = serde_json::to_vec(&Meta { target, started })?;
    if let Err(error) = scriba_core::atomic::write_atomic(&path.with_extension("json"), &meta) {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok((path, file))
}

/// Apaga uma gravação: a que já virou nota ou a que nunca teve som, que
/// [`list`] não mostra.
pub fn remove(wav: &Path) -> io::Result<()> {
    fs::remove_file(wav)?;
    remove_companions(wav)
}

/// Apaga o que fica ao lado do WAV: o `.json` e, se o app caiu ao compactar, o
/// FLAC inteiro ou pela metade, que também é o som.
fn remove_companions(wav: &Path) -> io::Result<()> {
    let (Some(dir), Some(stem)) = (wav.parent(), wav.file_stem()) else {
        return Ok(());
    };
    let prefix = format!("{}.", stem.to_string_lossy());
    for entry in fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        if name.starts_with(&prefix) && path != wav {
            fs::remove_file(&path)?;
        }
    }
    Ok(())
}

/// Joga fora uma gravação: o som vai para a lixeira do sistema.
pub(crate) fn discard(wav: &Path) -> Result<(), trash::Error> {
    trash::delete(wav)?;
    // Sem o WAV, o que ficar não é mais listado.
    let _ = remove_companions(wav);
    Ok(())
}

fn new_file(dir: &Path, stamp: u128) -> io::Result<(PathBuf, File)> {
    let mut number = 0;
    loop {
        let path = dir.join(format!("rec-{stamp}-{number}.wav"));
        match File::create_new(&path) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => number += 1,
            file => return Ok((path, file?)),
        }
    }
}

/// As gravações de `dir` que têm som, da mais antiga à mais nova.
pub fn list(dir: &Path) -> Vec<Pending> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<Pending> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "wav"))
        .filter_map(read)
        .collect();
    found.sort_by_key(|pending| pending.started);
    found
}

fn read(wav: PathBuf) -> Option<Pending> {
    let sound = WavReader::open(&wav).ok()?;
    let (duration, meeting) = (sound.duration(), sound.is_meeting());
    if duration.is_zero() {
        return None;
    }
    let meta = fs::read(wav.with_extension("json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Meta>(&bytes).ok());
    let (target, started) = match meta {
        Some(meta) => (Some(meta.target), meta.started),
        None => (None, fs::metadata(&wav).and_then(|m| m.modified()).ok()?),
    };
    Some(Pending {
        wav,
        target,
        started,
        duration,
        meeting,
    })
}
