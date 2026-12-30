//! Um áudio de cada vez, numa thread própria: o app nunca espera pelo arquivo
//! nem pelo driver de áudio.

use std::fs::File;
use std::io::{self, BufReader};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;

use rodio::{Decoder, Source as _};
use scriba_shell::settings::SPEED_RANGE;

use crate::flac::is_meeting;
use crate::output::{Output, Sink};
use crate::stretch::Stretch;

/// De quanto em quanto tempo a saída recebe mais som.
const TICK: Duration = Duration::from_millis(20);
/// Quanto som fica entregue à saída e ainda não ouvido.
const AHEAD: Duration = Duration::from_millis(200);
/// Quadros lidos do arquivo de cada vez.
const CHUNK: usize = 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayError {
    /// O arquivo não pôde ser lido.
    File(io::ErrorKind),
    /// Formato que o Scriba não toca, ou arquivo estragado.
    Format,
    Output(String),
}

/// O que está no tocador.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playback {
    pub path: PathBuf,
    pub playing: bool,
    /// Do que já saiu, não do que foi lido do arquivo.
    pub position: Duration,
    /// `None` até ser conhecida.
    pub duration: Option<Duration>,
    pub error: Option<PlayError>,
}

enum Request {
    Play(PathBuf, Duration),
    Pause,
    Resume,
    Seek(Duration),
    Speed(f32),
    Counted(PathBuf, Duration),
    Quit,
}

/// O tocador do app. Soltar para o som.
pub struct Player {
    requests: Sender<Request>,
    playback: async_channel::Receiver<Playback>,
}

impl Player {
    pub fn new(output: Arc<dyn Output>) -> io::Result<Self> {
        let (requests, asked) = channel();
        let (tell, playback) = async_channel::unbounded();
        let replies = requests.clone();
        std::thread::Builder::new()
            .name("scriba-player".into())
            .spawn(move || Engine::new(output, replies).run(&asked, &tell))?;
        Ok(Self { requests, playback })
    }

    /// Toca `path` do começo, no lugar do que estiver tocando.
    pub fn play(&self, path: PathBuf) {
        self.play_from(path, Duration::ZERO);
    }

    /// Como [`Self::play`], já de um ponto: a saída não abre para o começo.
    pub fn play_from(&self, path: PathBuf, from: Duration) {
        self.ask(Request::Play(path, from));
    }

    pub fn pause(&self) {
        self.ask(Request::Pause);
    }

    /// Continua de onde parou; o que chegou ao fim volta ao começo.
    pub fn resume(&self) {
        self.ask(Request::Resume);
    }

    pub fn seek(&self, position: Duration) {
        self.ask(Request::Seek(position));
    }

    /// De 0,75 a 2 vezes, sem mudar o tom; vale também para os próximos.
    pub fn set_speed(&self, speed: f32) {
        self.ask(Request::Speed(speed));
    }

    /// Um aviso a cada mudança. Há um só ouvinte: cada aviso vai para um
    /// receptor só, e o que não é lido se acumula.
    pub fn playback(&self) -> async_channel::Receiver<Playback> {
        self.playback.clone()
    }

    fn ask(&self, request: Request) {
        // A thread só acaba quando o `Player` é solto.
        let _ = self.requests.send(request);
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.ask(Request::Quit);
    }
}

struct Engine {
    output: Arc<dyn Output>,
    /// Por onde a contagem da duração responde.
    requests: Sender<Request>,
    speed: f32,
    now: Option<Playback>,
    /// O som saindo; `None` parado, em pausa ou no fim.
    voice: Option<Voice>,
}

impl Engine {
    /// Criada já na thread: a saída aberta não muda de thread.
    fn new(output: Arc<dyn Output>, requests: Sender<Request>) -> Self {
        Self {
            output,
            requests,
            speed: 1.,
            now: None,
            voice: None,
        }
    }

    fn run(mut self, asked: &Receiver<Request>, tell: &async_channel::Sender<Playback>) {
        let mut told = None;
        let mut waiting = None;
        loop {
            // Parada, a thread só acorda com um pedido.
            let request = match (waiting.take(), &self.voice) {
                (Some(request), _) => Ok(request),
                (None, Some(_)) => asked.recv_timeout(TICK),
                (None, None) => asked.recv().map_err(|_| RecvTimeoutError::Disconnected),
            };
            match request {
                Ok(Request::Quit) | Err(RecvTimeoutError::Disconnected) => return,
                // Arrastar a barra enfileira muitos pulos, e cada um reabre o
                // arquivo: só o último vale.
                Ok(Request::Seek(mut to)) => {
                    waiting = loop {
                        match asked.try_recv() {
                            Ok(Request::Seek(later)) => to = later,
                            other => break other.ok(),
                        }
                    };
                    self.seek(to);
                }
                Ok(request) => {
                    // Quem pede para tocar já mostra que toca: a resposta vai
                    // mesmo igual à anterior, como numa saída que falha de novo.
                    if matches!(request, Request::Play(..) | Request::Resume) {
                        told = None;
                    }
                    self.obey(request);
                }
                Err(RecvTimeoutError::Timeout) => {}
            }
            self.advance();
            if self.now != told {
                told.clone_from(&self.now);
                if let Some(now) = told.clone() {
                    // Sem ninguém ouvindo, o som continua.
                    let _ = tell.send_blocking(now);
                }
            }
        }
    }

    fn obey(&mut self, request: Request) {
        match request {
            Request::Play(path, from) => {
                self.voice = None;
                self.now = Some(Playback {
                    path,
                    playing: false,
                    position: Duration::ZERO,
                    duration: None,
                    error: None,
                });
                self.measure();
                let end = self.now.as_ref().and_then(|now| now.duration);
                self.start(end.map_or(from, |end| from.min(end)));
            }
            Request::Pause => self.halt(),
            Request::Resume => self.resume(),
            Request::Seek(to) => self.seek(to),
            Request::Speed(speed) => self.set_speed(speed),
            Request::Counted(path, duration) => {
                if let Some(now) = self.now.as_mut().filter(|now| now.path == path) {
                    now.duration = Some(duration);
                    now.position = now.position.min(duration);
                }
            }
            Request::Quit => {}
        }
    }

    fn resume(&mut self) {
        let Some(now) = self.now.as_ref().filter(|_| self.voice.is_none()) else {
            return;
        };
        let ended = now.duration.is_some_and(|end| now.position >= end);
        self.start(if ended { Duration::ZERO } else { now.position });
    }

    fn seek(&mut self, to: Duration) {
        let Some(now) = &mut self.now else {
            return;
        };
        let to = now.duration.map_or(to, |end| to.min(end));
        now.position = to;
        if self.voice.take().is_some() {
            self.start(to);
        }
    }

    fn set_speed(&mut self, speed: f32) {
        let limited = speed.clamp(*SPEED_RANGE.start(), *SPEED_RANGE.end());
        if !speed.is_finite() || limited == self.speed {
            return;
        }
        self.speed = limited;
        // A saída já tem som na velocidade antiga: recomeça de onde está.
        if self.voice.is_some() {
            self.halt();
            if let Some(position) = self.now.as_ref().map(|now| now.position) {
                self.start(position);
            }
        }
    }

    /// Começa a tocar de `from`; do fim não há o que tocar.
    fn start(&mut self, from: Duration) {
        let Some(now) = &mut self.now else {
            return;
        };
        now.position = from;
        now.error = None;
        if now.duration.is_none_or(|end| from < end) {
            match Voice::start(self.output.as_ref(), &now.path, from, self.speed) {
                Ok(Some(voice)) => self.voice = Some(voice),
                // Sem a duração não há como limitar o pulo: passar do fim é
                // chegar a ele.
                Ok(None) if now.duration.is_none() => {}
                Ok(None) => now.error = Some(PlayError::Format),
                Err(error) => now.error = Some(error),
            }
        }
        now.playing = self.voice.is_some();
    }

    /// Entrega mais som e anota até onde se ouviu.
    fn advance(&mut self) {
        let Some(now) = &mut self.now else {
            return;
        };
        match self.voice.as_mut().map(Voice::feed) {
            Some(Ok((position, ended))) => {
                now.position = now.duration.map_or(position, |end| position.min(end));
                if ended {
                    now.position = now.duration.unwrap_or(position);
                    self.voice = None;
                }
            }
            Some(Err(error)) => {
                now.error = Some(error);
                self.voice = None;
            }
            None => {}
        }
        now.playing = self.voice.is_some();
    }

    fn halt(&mut self) {
        self.advance();
        self.voice = None;
        if let Some(now) = &mut self.now {
            now.playing = false;
        }
    }

    /// A duração pelo cabeçalho; sem ele, conta noutra thread.
    fn measure(&mut self) {
        let Some(now) = &mut self.now else {
            return;
        };
        // O arquivo que não abre é avisado por quem vai tocá-lo.
        let Ok(audio) = open(&now.path) else {
            return;
        };
        now.duration = audio.total_duration();
        if now.duration.is_none() {
            let (path, requests) = (now.path.clone(), self.requests.clone());
            // Sem a thread, a duração só fica desconhecida.
            let _ = std::thread::Builder::new()
                .name("scriba-duration".into())
                .spawn(move || {
                    if let Ok(duration) = count(audio) {
                        let _ = requests.send(Request::Counted(path, duration));
                    }
                });
        }
    }
}

/// Um arquivo a caminho da saída, numa velocidade.
struct Voice {
    audio: Audio,
    stretch: Stretch,
    sink: Box<dyn Sink>,
    from: Duration,
    speed: f32,
    rate: u32,
    /// Do arquivo.
    channels: usize,
    /// Uma reunião: os dois lados saem juntos, num canal só.
    joined: bool,
    /// Quadros entregues à saída.
    written: u64,
    /// O arquivo acabou.
    drained: bool,
}

impl Voice {
    /// `None` se não deu para pular até `from`.
    fn start(
        output: &dyn Output,
        path: &Path,
        from: Duration,
        speed: f32,
    ) -> Result<Option<Self>, PlayError> {
        let mut audio = open(path)?;
        if !from.is_zero() && !guarded(|| Ok(audio.try_seek(from).is_ok()))? {
            return Ok(None);
        }
        let (rate, channels) = (audio.sample_rate().get(), audio.channels().get());
        let joined = channels == 2 && is_meeting(path);
        let heard = if joined { 1 } else { channels };
        Ok(Some(Self {
            stretch: Stretch::new(rate, heard, speed),
            sink: output.open(rate, heard).map_err(PlayError::Output)?,
            audio,
            from,
            speed,
            rate,
            channels: usize::from(channels),
            joined,
            written: 0,
            drained: false,
        }))
    }

    /// Completa a fila da saída. Devolve a posição no arquivo do que já saiu
    /// e se não há mais o que sair.
    fn feed(&mut self) -> Result<(Duration, bool), PlayError> {
        let played = self.sink.played().map_err(PlayError::Output)?;
        let ahead = AHEAD.as_millis() as u64 * u64::from(self.rate) / 1000;
        while !self.drained && self.written < played + ahead {
            let samples = CHUNK * self.channels;
            let mut block: Vec<f32> = guarded(|| Ok(self.audio.by_ref().take(samples).collect()))?;
            if self.joined {
                block = join(&block);
            }
            let sound = if block.is_empty() {
                self.drained = true;
                self.stretch.finish()
            } else {
                self.stretch.push(block)
            };
            let channels = if self.joined { 1 } else { self.channels };
            self.written += (sound.len() / channels) as u64;
            self.sink.write(sound);
        }
        let heard = played as f64 / f64::from(self.rate) * f64::from(self.speed);
        let position = self.from + Duration::from_secs_f64(heard);
        Ok((position, self.drained && played >= self.written))
    }
}

/// Os dois lados de uma reunião num canal só. Raramente falam juntos: somar
/// mantém o volume de cada um.
fn join(sides: &[f32]) -> Vec<f32> {
    let (frames, _) = sides.as_chunks();
    let joined = frames.iter().map(|[own, others]| own + others);
    joined.map(|sample| sample.clamp(-1., 1.)).collect()
}

pub(crate) type Audio = Decoder<BufReader<File>>;

pub(crate) fn open(path: &Path) -> Result<Audio, PlayError> {
    let unreadable = |error: io::Error| PlayError::File(error.kind());
    let file = File::open(path).map_err(unreadable)?;
    let length = file.metadata().map_err(unreadable)?.len();
    let mut builder = Decoder::builder()
        .with_data(BufReader::new(file))
        .with_seekable(true);
    // Sabendo o tamanho, o `symphonia` chuta a duração do MP3 sem cabeçalho,
    // e não deixa pular além do chute.
    let mp3 = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("mp3"));
    if !mp3 {
        builder = builder.with_byte_len(length);
    }
    guarded(|| {
        let audio = builder.build().map_err(|_| PlayError::Format)?;
        // Um cabeçalho sem canais ou sem taxa só derruba quando perguntado.
        let _ = (audio.channels(), audio.sample_rate());
        Ok(audio)
    })
}

/// Um arquivo estragado pode derrubar o `symphonia` (divisão por zero num
/// arquivo cortado): aqui isso vira erro, e a thread segue.
pub(crate) fn guarded<T>(decode: impl FnOnce() -> Result<T, PlayError>) -> Result<T, PlayError> {
    catch_unwind(AssertUnwindSafe(decode)).unwrap_or(Err(PlayError::Format))
}

/// Quanto dura `path`: pelo cabeçalho ou, sem ele (MP3), contando as amostras.
/// Contar pode levar segundos: fora da thread da interface.
pub fn duration(path: &Path) -> Result<Duration, PlayError> {
    let audio = open(path)?;
    match audio.total_duration() {
        Some(duration) => Ok(duration),
        None => count(audio),
    }
}

fn count(audio: Audio) -> Result<Duration, PlayError> {
    let rate = f64::from(audio.sample_rate().get());
    let channels = usize::from(audio.channels().get());
    let frames = guarded(|| Ok(audio.count()))? / channels;
    Ok(Duration::from_secs_f64(frames as f64 / rate))
}
