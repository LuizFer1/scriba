//! A gravação, numa thread própria: o app nunca espera pelo driver de áudio.

use std::io::{self, Seek, Write};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

use crate::input::{InputError, QUEUE};
use crate::sources::{Source, Sources};
use crate::watch::{Mute, Watch};
use crate::wav::WavWriter;

/// Quanto esperar por som antes de olhar os pedidos.
const TICK: Duration = Duration::from_millis(50);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordError {
    /// O microfone.
    Input(InputError),
    /// O som do computador não abriu.
    Computer(InputError),
    /// O temporário não pôde ser gravado (disco cheio, por exemplo).
    Disk(io::ErrorKind),
}

/// O que falta do som do computador numa reunião, ou do microfone. A gravação
/// continua.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// A saída sumiu no meio; daqui em diante, só o microfone.
    Lost,
    /// Há um bom tempo nada toca.
    Quiet,
    /// Nada tocou, do começo ao fim; chega no fim.
    Silent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Quatro vezes por segundo de som gravado; o nível, o do microfone, vai de
    /// 0 a 5.
    Progress { duration: Duration, level: u8 },
    /// Só quando muda; `None` se não falta mais.
    Computer(Option<Missing>),
    /// Como [`Self::Computer`], do microfone: ele não deu som nenhum até agora.
    Microphone(Option<Missing>),
    /// A última: o arquivo está fechado, com o que deu para gravar.
    Ended {
        duration: Duration,
        error: Option<RecordError>,
    },
}

enum Request {
    Pause,
    Resume,
    HearAll,
    Stop,
}

/// Uma gravação em andamento. Soltar também para.
pub struct Recorder {
    requests: Sender<Request>,
    status: async_channel::Receiver<Status>,
}

impl Recorder {
    /// Começa a gravar em `out` o que o microfone ouve e, numa reunião, o que o
    /// computador toca, no outro canal. A falha em abrir um dos dois chega em
    /// [`Status::Ended`].
    pub fn start(
        microphone: Source,
        computer: Option<Source>,
        out: impl Write + Seek + Send + 'static,
    ) -> io::Result<Self> {
        let (requests, asked) = channel();
        let (tell, status) = async_channel::unbounded();
        std::thread::Builder::new()
            .name("scriba-recorder".into())
            .spawn(move || {
                let opened = Sources::open(&microphone, computer.as_ref());
                let (duration, error) = match opened {
                    Ok(sources) => record(sources, out, &asked, &tell),
                    Err(error) => (Duration::ZERO, Some(error)),
                };
                // Sem ninguém ouvindo, o arquivo já está salvo.
                let _ = tell.send_blocking(Status::Ended { duration, error });
            })?;
        Ok(Self { requests, status })
    }

    pub fn pause(&self) {
        self.ask(Request::Pause);
    }

    pub fn resume(&self) {
        self.ask(Request::Resume);
    }

    /// Numa reunião, passa a ouvir todas as saídas do computador.
    pub fn hear_all(&self) {
        self.ask(Request::HearAll);
    }

    pub fn stop(&self) {
        self.ask(Request::Stop);
    }

    pub fn status(&self) -> async_channel::Receiver<Status> {
        self.status.clone()
    }

    fn ask(&self, request: Request) {
        // Depois do fim não há quem atenda, e não há o que pedir.
        let _ = self.requests.send(request);
    }
}

/// Grava até pedirem para parar ou algo falhar. Devolve quanto ficou em `out`,
/// já fechado.
fn record(
    mut sources: Sources,
    out: impl Write + Seek,
    asked: &Receiver<Request>,
    tell: &async_channel::Sender<Status>,
) -> (Duration, Option<RecordError>) {
    let mut track = match Track::new(sources.rate, sources.channels(), out) {
        Ok(track) => track,
        Err(error) => return (Duration::ZERO, Some(disk(error))),
    };
    let mut wishes = Wishes::default();
    let error = loop {
        let block = sources.read(TICK);
        // Pedidos depois do som: o que foi pedido antes dele chegar já vale.
        wishes.gather(asked);
        if std::mem::take(&mut wishes.hear_all) {
            sources.hear_all();
            track.watch.iter_mut().for_each(Watch::restart);
        }
        match block {
            Ok(block) if !wishes.paused => match track.add(&block) {
                Ok(Some(progress)) => {
                    let _ = tell.send_blocking(progress);
                }
                Ok(None) => {}
                Err(error) => break Some(disk(error)),
            },
            Ok(_) => {}
            Err(error) => break Some(RecordError::Input(error)),
        }
        if let Some(watch) = &mut track.watch
            && let Some(missing) = watch.news(sources.lost_computer())
        {
            let _ = tell.send_blocking(Status::Computer(missing));
        }
        if let Some(missing) = track.mute.news() {
            let _ = tell.send_blocking(Status::Microphone(missing));
        }
        if wishes.stop && wishes.paused {
            break None;
        }
        if wishes.stop {
            break drain(&mut sources, &mut track).err().map(disk);
        }
    };
    // Depois de uma falha de disco, mais som entraria fora do lugar.
    let closed = match error {
        Some(RecordError::Disk(_)) => track.wav.update_header(),
        _ => track.finish(&sources.finish()),
    };
    let silent = track.watch.as_ref().is_some_and(|watch| watch.silent);
    if silent && track.written > 0 {
        let _ = tell.send_blocking(Status::Computer(Some(Missing::Silent)));
    }
    if track.mute.is_mute() && track.written > 0 {
        let _ = tell.send_blocking(Status::Microphone(Some(Missing::Silent)));
    }
    (track.duration(), error.or(closed.map_err(disk).err()))
}

/// Grava o que já estava na fila ao parar: com o disco lento, são segundos.
fn drain(sources: &mut Sources, track: &mut Track<impl Write + Seek>) -> io::Result<()> {
    for _ in 0..QUEUE {
        match sources.read(Duration::ZERO) {
            Ok(block) if !block.is_empty() => track.add(&block)?,
            _ => break,
        };
    }
    Ok(())
}

/// O que já se pediu à gravação.
#[derive(Default)]
struct Wishes {
    paused: bool,
    hear_all: bool,
    stop: bool,
}

impl Wishes {
    /// Junta os pedidos à espera.
    fn gather(&mut self, asked: &Receiver<Request>) {
        loop {
            match asked.try_recv() {
                Ok(Request::Pause) => self.paused = true,
                Ok(Request::Resume) => self.paused = false,
                Ok(Request::HearAll) => self.hear_all = true,
                Ok(Request::Stop) | Err(TryRecvError::Disconnected) => {
                    self.stop = true;
                    return;
                }
                Err(TryRecvError::Empty) => return,
            }
        }
    }
}

fn disk(error: io::Error) -> RecordError {
    RecordError::Disk(error.kind())
}

/// O som a caminho do arquivo, em quadros: uma amostra de cada canal.
struct Track<W> {
    wav: WavWriter<W>,
    channels: usize,
    rate: u32,
    written: u64,
    /// Quadros desde que o cabeçalho foi regravado.
    undeclared: usize,
    /// Quadros, e a soma dos quadrados do microfone, desde o último aviso.
    heard: usize,
    energy: f32,
    /// Só numa reunião.
    watch: Option<Watch>,
    mute: Mute,
}

impl<W: Write + Seek> Track<W> {
    fn new(rate: u32, channels: u16, out: W) -> io::Result<Self> {
        Ok(Self {
            wav: WavWriter::new(out, rate, channels)?,
            channels: usize::from(channels),
            rate,
            written: 0,
            undeclared: 0,
            heard: 0,
            energy: 0.,
            watch: (channels > 1).then(|| Watch::new(rate)),
            mute: Mute::new(rate),
        })
    }

    fn add(&mut self, block: &[f32]) -> io::Result<Option<Status>> {
        self.write(block)?;
        // Meio segundo sem declarar, no máximo.
        if self.undeclared >= self.rate as usize / 2 {
            self.wav.update_header()?;
            self.undeclared = 0;
        }
        if self.heard < self.rate as usize / 4 {
            return Ok(None);
        }
        let level = level(self.energy / self.heard as f32);
        (self.heard, self.energy) = (0, 0.);
        Ok(Some(Status::Progress {
            duration: self.duration(),
            level,
        }))
    }

    fn write(&mut self, block: &[f32]) -> io::Result<()> {
        let samples: Vec<i16> = block
            .iter()
            .map(|s| (s.clamp(-1., 1.) * f32::from(i16::MAX)).round() as i16)
            .collect();
        self.wav.write(&samples)?;
        let frames = block.len() / self.channels;
        self.written += frames as u64;
        self.undeclared += frames;
        self.heard += frames;
        for frame in block.chunks_exact(self.channels) {
            self.energy += frame[0] * frame[0];
            self.mute.hear(frame[0]);
            if let (Some(watch), Some(computer)) = (&mut self.watch, frame.get(1)) {
                watch.hear(*computer);
            }
        }
        Ok(())
    }

    /// Escreve `tail`, o fim do som, e fecha o cabeçalho, o que der.
    fn finish(&mut self, tail: &[f32]) -> io::Result<()> {
        let written = self.write(tail);
        written.and(self.wav.update_header())
    }

    fn duration(&self) -> Duration {
        Duration::from_secs_f64(self.written as f64 / f64::from(self.rate))
    }
}

/// De 0 (silêncio, abaixo de -50 dB) a 5 (acima de -18 dB).
fn level(mean_square: f32) -> u8 {
    let decibels = 10. * mean_square.log10();
    ((decibels + 50.) / 8.).ceil().clamp(0., 5.) as u8
}
