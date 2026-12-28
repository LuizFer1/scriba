//! Traz um modelo para o disco. Continua de onde parou, e só entrega o arquivo
//! depois de conferir o tamanho e a soma.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Read, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant};

use sha2::{Digest as _, Sha256};

use super::machine;
use super::models::Model;

/// Sem receber nada por este tempo, a conexão é dada como perdida. Não há prazo
/// para o arquivo todo: numa conexão lenta ele leva horas.
const SILENCE: Duration = Duration::from_secs(30);
/// De quanto em quanto tempo se olha se é para parar.
const TICK: Duration = Duration::from_millis(100);
/// O que se deixa livre no disco além do modelo.
const MARGIN: u64 = 64 << 20;

/// De onde vem o arquivo.
pub trait Source: Send + Sync {
    /// O conteúdo de `url` a partir do byte `from`.
    fn fetch(&self, url: &str, from: u64) -> io::Result<Body>;
}

pub struct Body {
    /// O byte em que `reader` começa: zero se o servidor não sabe continuar.
    pub from: u64,
    pub reader: Box<dyn Read + Send>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Quantos bytes já estão no disco.
    Received(u64),
    /// Chegou inteiro; falta comparar com o original.
    Checking,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadError {
    /// A pessoa cancelou.
    Stopped,
    /// Faltam `missing` bytes no disco.
    NoSpace {
        missing: u64,
    },
    /// A conexão falhou ou emudeceu.
    Interrupted,
    /// O que chegou não é o arquivo esperado, e foi apagado.
    Damaged,
    /// Outro Scriba aberto já baixa este modelo.
    Busy,
    Disk(io::ErrorKind),
}

impl From<io::Error> for DownloadError {
    fn from(error: io::Error) -> Self {
        Self::Disk(error.kind())
    }
}

/// A pasta dos modelos e o caminho até eles.
#[derive(Clone)]
pub struct Store {
    pub folder: PathBuf,
    pub source: Arc<dyn Source>,
    /// Quanto cabe no disco de uma pasta.
    pub free: fn(&Path) -> Option<u64>,
    pub silence: Duration,
}

impl Store {
    /// Os modelos em `folder`, vindos da internet.
    pub fn system(folder: PathBuf) -> Self {
        Self {
            folder,
            source: Arc::new(Http::new()),
            free: machine::free_disk,
            silence: SILENCE,
        }
    }

    /// Baixa `model`, contando a `tell` como vai. Leva minutos: fora da thread
    /// da interface. Ao falhar, o que chegou fica para a próxima vez.
    pub fn download(
        &self,
        model: &'static Model,
        stop: &AtomicBool,
        tell: &mut dyn FnMut(Step),
    ) -> Result<(), DownloadError> {
        fs::create_dir_all(&self.folder)?;
        let path = model.part(&self.folder);
        let mut options = OpenOptions::new();
        let mut part = options
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)?;
        part.try_lock().map_err(|error| match error {
            TryLockError::WouldBlock => DownloadError::Busy,
            TryLockError::Error(error) => error.into(),
        })?;
        // Outro Scriba pode ter acabado enquanto este abria o arquivo.
        if model.is_ready(&self.folder) {
            drop(part);
            let _ = fs::remove_file(path);
            return Ok(());
        }
        let mut have = part.metadata()?.len();
        if have > model.bytes {
            part.set_len(0)?;
            have = 0;
        }
        let needed = model.bytes - have;
        if let Some(free) = (self.free)(&self.folder)
            && free < needed + MARGIN
        {
            let missing = needed + MARGIN - free;
            return Err(DownloadError::NoSpace { missing });
        }
        if needed > 0 {
            self.receive(model, &mut part, have, stop, tell)?;
        }
        tell(Step::Checking);
        part.sync_all()?;
        if sum(&mut part, stop)? != model.sha256 {
            drop(part);
            fs::remove_file(path)?;
            return Err(DownloadError::Damaged);
        }
        // Ainda trancado: ninguém recomeça o arquivo no meio da troca de nome.
        fs::rename(path, model.file(&self.folder))?;
        Ok(())
    }

    /// Completa `part`, que tem `have` bytes.
    fn receive(
        &self,
        model: &'static Model,
        part: &mut File,
        mut have: u64,
        stop: &AtomicBool,
        tell: &mut dyn FnMut(Step),
    ) -> Result<(), DownloadError> {
        let blocks = pump(self.source.clone(), model.url, have)?;
        part.seek(SeekFrom::Start(have))?;
        tell(Step::Received(have));
        let mut heard = Instant::now();
        loop {
            if stop.load(Ordering::Relaxed) {
                return Err(DownloadError::Stopped);
            }
            match blocks.recv_timeout(TICK) {
                Ok(Block::From(from)) if from == have => {}
                Ok(Block::From(0)) => {
                    part.set_len(0)?;
                    part.rewind()?;
                    have = 0;
                }
                Ok(Block::From(_)) => return Err(DownloadError::Interrupted),
                Ok(Block::Bytes(bytes)) => {
                    have += bytes.len() as u64;
                    if have > model.bytes {
                        part.set_len(0)?;
                        return Err(DownloadError::Damaged);
                    }
                    part.write_all(&bytes)?;
                    tell(Step::Received(have));
                }
                Err(RecvTimeoutError::Timeout) if heard.elapsed() < self.silence => continue,
                Err(_) if have == model.bytes => return Ok(()),
                Err(_) => return Err(DownloadError::Interrupted),
            }
            heard = Instant::now();
        }
    }
}

enum Block {
    /// O byte em que a resposta começa.
    From(u64),
    Bytes(Vec<u8>),
}

/// Lê `url` noutra thread: uma leitura parada na rede não prende quem cancela.
/// O fim, bom ou ruim, fecha o canal.
fn pump(source: Arc<dyn Source>, url: &'static str, from: u64) -> io::Result<Receiver<Block>> {
    let (send, blocks) = sync_channel(4);
    std::thread::Builder::new()
        .name("scriba-model".into())
        .spawn(move || {
            if let Err(error) = read_all(&*source, url, from, &send) {
                eprintln!("scriba: o download do modelo parou: {error}");
            }
        })?;
    Ok(blocks)
}

fn read_all(source: &dyn Source, url: &str, from: u64, send: &SyncSender<Block>) -> io::Result<()> {
    let mut body = source.fetch(url, from)?;
    // Sem ninguém do outro lado, o download foi cancelado.
    let mut open = send.send(Block::From(body.from)).is_ok();
    let mut buffer = vec![0; 64 << 10];
    while open {
        let read = body.reader.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        open = send.send(Block::Bytes(buffer[..read].to_vec())).is_ok();
    }
    Ok(())
}

/// A soma SHA-256 do arquivo inteiro, em hexadecimal.
fn sum(file: &mut File, stop: &AtomicBool) -> Result<String, DownloadError> {
    file.rewind()?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        if stop.load(Ordering::Relaxed) {
            return Err(DownloadError::Stopped);
        }
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// A internet de verdade.
struct Http(ureq::Agent);

impl Http {
    fn new() -> Self {
        let tls = ureq::tls::TlsConfig::builder()
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            // O endereço leva a outro servidor, que também precisa ser HTTPS.
            .https_only(true)
            .timeout_connect(Some(SILENCE))
            .timeout_recv_response(Some(SILENCE))
            .user_agent("scriba")
            .tls_config(tls)
            .build();
        Self(config.into())
    }
}

impl Source for Http {
    fn fetch(&self, url: &str, from: u64) -> io::Result<Body> {
        let mut request = self.0.get(url);
        if from > 0 {
            request = request.header("Range", format!("bytes={from}-"));
        }
        let response = request.call().map_err(io::Error::other)?;
        let continues = response.status().as_u16() == 206;
        Ok(Body {
            from: if continues { from } else { 0 },
            reader: Box::new(response.into_body().into_reader()),
        })
    }
}
