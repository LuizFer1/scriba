//! O arquivo SQLite do cache.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, ErrorCode, OpenFlags, params};
use sha2::{Digest, Sha256};

use super::parallel_map;
use crate::vault::VaultPath;

/// Muda quando a tabela muda: um cache de outra versão é refeito.
const SCHEMA: i64 = 1;
/// Um arquivo mudado tão perto da leitura pode mudar de novo sem mudar a data
/// (a granularidade chega a 2 s no FAT): é lido outra vez na próxima abertura.
const SETTLED: Duration = Duration::from_secs(2);
/// Outro processo, ou a gravação que ainda não terminou.
const BUSY: Duration = Duration::from_secs(5);

/// O que se sabe de um arquivo do vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub path: VaultPath,
    /// `None` quando não dá para confiar: a próxima conferência relê o arquivo.
    pub modified: Option<SystemTime>,
    pub len: u64,
    /// Texto da nota; `None` para um anexo ou uma nota que não é UTF-8.
    pub content: Option<String>,
}

fn nanos(time: SystemTime) -> Option<i64> {
    i64::try_from(time.duration_since(UNIX_EPOCH).ok()?.as_nanos()).ok()
}

fn time(nanos: i64) -> Option<SystemTime> {
    let nanos = u64::try_from(nanos).ok()?;
    UNIX_EPOCH.checked_add(Duration::from_nanos(nanos))
}

fn hash(content: &str) -> Vec<u8> {
    Sha256::digest(content.as_bytes()).to_vec()
}

fn busy(error: &rusqlite::Error) -> bool {
    matches!(
        error.sqlite_error_code(),
        Some(ErrorCode::DatabaseBusy | ErrorCode::DatabaseLocked)
    )
}

fn discard(file: &Path) {
    let _ = fs::remove_file(file);
    for suffix in ["-journal", "-wal", "-shm"] {
        let mut side = file.as_os_str().to_owned();
        side.push(suffix);
        let _ = fs::remove_file(side);
    }
}

/// `Ok(None)` para um arquivo que abre mas não serve.
fn connect(file: &Path) -> rusqlite::Result<Option<Connection>> {
    let db = Connection::open(file)?;
    db.busy_timeout(BUSY)?;
    let version: i64 = db.query_row("PRAGMA user_version", [], |row| row.get(0))?;
    match version {
        0 => db.execute_batch(&format!(
            "BEGIN;
             CREATE TABLE files (
                 path TEXT PRIMARY KEY NOT NULL,
                 modified INTEGER,
                 len INTEGER NOT NULL,
                 read_at INTEGER NOT NULL,
                 content TEXT,
                 hash BLOB
             );
             PRAGMA user_version = {SCHEMA};
             COMMIT;"
        ))?,
        SCHEMA => {}
        _ => return Ok(None),
    }
    db.prepare("SELECT path, modified, len, read_at, content, hash FROM files")?;
    Ok(Some(db))
}

/// O cache de um vault.
pub struct Cache {
    file: PathBuf,
    db: Connection,
    /// Aberto só para ler: nunca grava, nem refaz um cache que falhou.
    read_only: bool,
}

impl Cache {
    /// O arquivo de cache, dentro de `dir`, do vault em `vault`.
    pub fn file_for(dir: &Path, vault: &Path) -> PathBuf {
        let digest = Sha256::digest(vault.as_os_str().as_encoded_bytes());
        let name: String = digest[..16].iter().map(|b| format!("{b:02x}")).collect();
        dir.join(format!("{name}.sqlite"))
    }

    /// Abre, criando ou refazendo o que for preciso. `None` quando não dá para
    /// usar um cache ali: a indexação segue sem ele.
    pub fn open(file: PathBuf) -> Option<Self> {
        fs::create_dir_all(file.parent()?).ok()?;
        match connect(&file) {
            Ok(Some(db)) => {
                return Some(Self {
                    file,
                    db,
                    read_only: false,
                });
            }
            // Está bom, só em uso: não apagar.
            Err(error) if busy(&error) => return None,
            Ok(None) | Err(_) => discard(&file),
        }
        let db = connect(&file).ok().flatten()?;
        Some(Self {
            file,
            db,
            read_only: false,
        })
    }

    /// Abre só para leitura, sem criar nem apagar nada. `None` quando o arquivo
    /// não existe, não é um cache desta versão ou está em uso.
    pub fn open_read_only(file: &Path) -> Option<Self> {
        let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
        let db = Connection::open_with_flags(file, flags).ok()?;
        db.busy_timeout(BUSY).ok()?;
        let version: i64 = db
            .query_row("PRAGMA user_version", [], |row| row.get(0))
            .ok()?;
        (version == SCHEMA).then_some(())?;
        db.prepare("SELECT path, modified, len, read_at, content, hash FROM files")
            .ok()?;
        Some(Self {
            file: file.to_owned(),
            db,
            read_only: true,
        })
    }

    /// Tudo o que está guardado. Um erro esvazia o cache e devolve nada.
    pub fn load(&mut self) -> Vec<Row> {
        match self.read() {
            Ok(rows) => rows,
            Err(error) => {
                if !busy(&error) && !self.read_only {
                    self.reset();
                }
                Vec::new()
            }
        }
    }

    fn read(&self) -> rusqlite::Result<Vec<Row>> {
        let mut query = self
            .db
            .prepare("SELECT path, modified, len, read_at, content, hash FROM files")?;
        let mut found = query.query([])?;
        let mut rows = Vec::new();
        let mut hashes = Vec::new();
        while let Some(row) = found.next()? {
            let path: String = row.get(0)?;
            let Ok(path) = VaultPath::new(&path) else {
                continue;
            };
            let len: i64 = row.get(2)?;
            let Ok(len) = u64::try_from(len) else {
                continue;
            };
            let modified: Option<i64> = row.get(1)?;
            let read_at: i64 = row.get(3)?;
            let modified = modified.and_then(time).filter(|modified| {
                let read_at = time(read_at);
                read_at.is_some_and(|read_at| *modified + SETTLED < read_at)
            });
            rows.push(Row {
                path,
                modified,
                len,
                content: row.get(4)?,
            });
            hashes.push(row.get::<_, Option<Vec<u8>>>(5)?);
        }
        // O SQLite não confere o conteúdo das páginas.
        let pairs: Vec<_> = rows.iter().zip(&hashes).collect();
        let intact = parallel_map(&pairs, |(row, stored)| {
            row.content.as_deref().map(hash) == **stored
        });
        for (row, intact) in rows.iter_mut().zip(intact) {
            if !intact {
                row.modified = None;
                row.content = None;
            }
        }
        Ok(rows)
    }

    /// Grava o que foi lido às `read_at` (ou depois) e apaga o que sumiu.
    pub fn store(
        &mut self,
        changed: &[Row],
        removed: &[VaultPath],
        read_at: SystemTime,
    ) -> rusqlite::Result<()> {
        let hashes = parallel_map(changed, |row| row.content.as_deref().map(hash));
        let tx = self.db.transaction()?;
        {
            let mut delete = tx.prepare("DELETE FROM files WHERE path = ?1")?;
            for path in removed {
                delete.execute([path.as_str()])?;
            }
            let mut insert = tx.prepare(
                "INSERT OR REPLACE INTO files (path, modified, len, read_at, content, hash)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            for (row, hash) in changed.iter().zip(hashes) {
                insert.execute(params![
                    row.path.as_str(),
                    row.modified.and_then(nanos),
                    i64::try_from(row.len).unwrap_or(i64::MAX),
                    nanos(read_at).unwrap_or(0),
                    row.content,
                    hash,
                ])?;
            }
        }
        tx.commit()
    }

    pub(crate) fn is_read_only(&self) -> bool {
        self.read_only
    }

    fn reset(&mut self) {
        let Ok(nowhere) = Connection::open_in_memory() else {
            return;
        };
        // No Windows um arquivo aberto não se apaga.
        self.db = nowhere;
        discard(&self.file);
        if let Ok(Some(db)) = connect(&self.file) {
            self.db = db;
        }
    }

    /// Passa o cache a uma thread que grava na ordem em que se pede, sem prender
    /// quem pede.
    pub fn into_writer(mut self) -> Writer {
        let (sender, batches) = mpsc::channel::<Batch>();
        let thread = std::thread::spawn(move || {
            for batch in batches {
                match self.store(&batch.changed, &batch.removed, batch.read_at) {
                    Ok(()) => {}
                    // Fica o que já havia; a próxima abertura confere as datas.
                    Err(error) if busy(&error) => {}
                    Err(error) => {
                        eprintln!("scriba: cache do índice desligado: {error}");
                        let file = self.file.clone();
                        drop(self);
                        discard(&file);
                        return;
                    }
                }
            }
        });
        Writer { sender, thread }
    }
}

struct Batch {
    changed: Vec<Row>,
    removed: Vec<VaultPath>,
    read_at: SystemTime,
}

/// A fila de gravação do cache.
pub struct Writer {
    sender: mpsc::Sender<Batch>,
    thread: JoinHandle<()>,
}

impl Writer {
    pub fn store(&self, changed: Vec<Row>, removed: Vec<VaultPath>, read_at: SystemTime) {
        if changed.is_empty() && removed.is_empty() {
            return;
        }
        // A thread só some depois de um erro, e aí não há cache.
        let _ = self.sender.send(Batch {
            changed,
            removed,
            read_at,
        });
    }

    /// Espera a fila esvaziar.
    pub fn finish(self) {
        drop(self.sender);
        let _ = self.thread.join();
    }
}
