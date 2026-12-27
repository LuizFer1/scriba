//! A gravação, numa thread própria: o app nunca espera pelo driver de áudio.

use std::io::{self, Seek, Write};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::time::Duration;

use crate::input::{Input, InputError, QUEUE, Stream};
use crate::resample::Resampler;
use crate::wav::WavWriter;

/// Taxa gravada; um microfone que entrega menos fica na dele.
const RATE: u32 = 16_000;
/// Quanto esperar por som antes de olhar os pedidos.
const TICK: Duration = Duration::from_millis(50);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RecordError {
    Input(InputError),
    /// O temporário não pôde ser gravado (disco cheio, por exemplo).
    Disk(io::ErrorKind),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Quatro vezes por segundo de som gravado; o nível vai de 0 a 5.
    Progress { duration: Duration, level: u8 },
    /// A última: o arquivo está fechado, com o que deu para gravar.
    Ended {
        duration: Duration,
        error: Option<RecordError>,
    },
}

enum Request {
    Pause,
    Resume,
    Stop,
}

/// Uma gravação em andamento. Soltar também para.
pub struct Recorder {
    requests: Sender<Request>,
    status: async_channel::Receiver<Status>,
}

impl Recorder {
    /// Começa a gravar em `out` o que o microfone `device` ouve. A falha em
    /// abrir o microfone chega em [`Status::Ended`].
    pub fn start(
        input: Arc<dyn Input>,
        device: Option<String>,
        out: impl Write + Seek + Send + 'static,
    ) -> io::Result<Self> {
        let (requests, asked) = channel();
        let (tell, status) = async_channel::unbounded();
        std::thread::Builder::new()
            .name("scriba-recorder".into())
            .spawn(move || {
                let device = device.as_deref();
                let (duration, error) = record(input.as_ref(), device, out, &asked, &tell);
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
    input: &dyn Input,
    device: Option<&str>,
    out: impl Write + Seek,
    asked: &Receiver<Request>,
    tell: &async_channel::Sender<Status>,
) -> (Duration, Option<RecordError>) {
    let opened = input
        .open(device)
        .map_err(RecordError::Input)
        .and_then(|stream| {
            let track = Track::new(stream.rate(), stream.channels(), out)?;
            Ok((stream, track))
        });
    let (mut stream, mut track) = match opened {
        Ok(opened) => opened,
        Err(error) => return (Duration::ZERO, Some(error)),
    };
    let mut paused = false;
    let error = loop {
        let block = stream.read(TICK);
        // Pedidos depois do som: o que foi pedido antes dele chegar já vale.
        let stop = obey(asked, &mut paused);
        match block {
            Ok(block) if !paused => match track.add(&block) {
                Ok(Some(progress)) => {
                    let _ = tell.send_blocking(progress);
                }
                Ok(None) => {}
                Err(error) => break Some(disk(error)),
            },
            Ok(_) => {}
            Err(error) => break Some(RecordError::Input(error)),
        }
        if stop && paused {
            break None;
        }
        if stop {
            break drain(stream.as_mut(), &mut track).err().map(disk);
        }
    };
    drop(stream);
    // Depois de uma falha de disco, mais som entraria fora do lugar.
    let closed = match error {
        Some(RecordError::Disk(_)) => track.wav.update_header(),
        _ => track.finish(),
    };
    (track.duration(), error.or(closed.map_err(disk).err()))
}

/// Grava o que já estava na fila ao parar: com o disco lento, são segundos.
fn drain(stream: &mut dyn Stream, track: &mut Track<impl Write + Seek>) -> io::Result<()> {
    for _ in 0..QUEUE {
        match stream.read(Duration::ZERO) {
            Ok(block) if !block.is_empty() => track.add(&block)?,
            _ => break,
        };
    }
    Ok(())
}

/// Atende os pedidos à espera; `true` se é para parar.
fn obey(asked: &Receiver<Request>, paused: &mut bool) -> bool {
    loop {
        match asked.try_recv() {
            Ok(Request::Pause) => *paused = true,
            Ok(Request::Resume) => *paused = false,
            Ok(Request::Stop) | Err(TryRecvError::Disconnected) => return true,
            Err(TryRecvError::Empty) => return false,
        }
    }
}

fn disk(error: io::Error) -> RecordError {
    RecordError::Disk(error.kind())
}

/// O som a caminho do arquivo: um canal só, na taxa gravada.
struct Track<W> {
    wav: WavWriter<W>,
    resampler: Option<Resampler>,
    channels: usize,
    rate: u32,
    written: u64,
    /// Amostras desde que o cabeçalho foi regravado.
    undeclared: usize,
    /// Amostras e soma dos quadrados desde o último aviso.
    heard: usize,
    energy: f32,
}

impl<W: Write + Seek> Track<W> {
    fn new(from: u32, channels: u16, out: W) -> Result<Self, RecordError> {
        if from == 0 || channels == 0 {
            let message = format!("{channels} channels at {from} Hz");
            return Err(RecordError::Input(InputError::Other(message)));
        }
        let rate = from.min(RATE);
        Ok(Self {
            wav: WavWriter::new(out, rate).map_err(disk)?,
            resampler: (from > rate).then(|| Resampler::new(from as usize, rate as usize)),
            channels: usize::from(channels),
            rate,
            written: 0,
            undeclared: 0,
            heard: 0,
            energy: 0.,
        })
    }

    fn add(&mut self, block: &[f32]) -> io::Result<Option<Status>> {
        let frames = block.chunks_exact(self.channels);
        let mono: Vec<f32> = frames
            .map(|frame| frame.iter().sum::<f32>() / self.channels as f32)
            .collect();
        let sound = match &mut self.resampler {
            Some(resampler) => resampler.push(&mono),
            None => mono,
        };
        self.write(&sound)?;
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

    fn write(&mut self, sound: &[f32]) -> io::Result<()> {
        let samples: Vec<i16> = sound
            .iter()
            .map(|s| (s.clamp(-1., 1.) * f32::from(i16::MAX)).round() as i16)
            .collect();
        self.wav.write(&samples)?;
        self.written += samples.len() as u64;
        self.undeclared += samples.len();
        self.heard += sound.len();
        self.energy += sound.iter().map(|s| s * s).sum::<f32>();
        Ok(())
    }

    /// Escreve o fim que o filtro segurava e fecha o cabeçalho, o que der.
    fn finish(&mut self) -> io::Result<()> {
        let tail = self.resampler.as_mut().map(Resampler::finish);
        let written = self.write(&tail.unwrap_or_default());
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
