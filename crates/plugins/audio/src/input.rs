//! De onde vem o som: a interface que os testes imitam e o microfone de
//! verdade, pelo `cpal`. O do `rodio` não serve: guarda só 100 ms e desiste
//! da gravação em qualquer aviso.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

use rodio::cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rodio::cpal::{self, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig};

/// Blocos na fila entre o driver e quem grava: uns 10 s.
pub(crate) const QUEUE: usize = 1000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputError {
    /// Nenhum microfone, ou o escolhido não está ligado.
    NoDevice,
    /// O sistema não deixa usar o microfone.
    Denied,
    /// Parou no meio.
    Lost,
    Other(String),
}

pub trait Input: Send + Sync {
    /// Abre o microfone de nome `device`, ou o do sistema.
    fn open(&self, device: Option<&str>) -> Result<Box<dyn Stream>, InputError>;
    /// Os nomes que [`Self::open`] aceita; vazio se não dá para listar.
    fn devices(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Um microfone aberto. Soltar fecha.
pub trait Stream {
    fn rate(&self) -> u32;
    fn channels(&self) -> u16;
    /// Espera até `wait` pelo próximo bloco, com os canais intercalados; vazio
    /// se nada chegou.
    fn read(&mut self, wait: Duration) -> Result<Vec<f32>, InputError>;
}

/// Os microfones do computador.
pub struct Microphone;

impl Input for Microphone {
    fn open(&self, device: Option<&str>) -> Result<Box<dyn Stream>, InputError> {
        let device = find(device)?;
        let supported = device.default_input_config().map_err(open_error)?;
        let config = supported.config();
        let (send, blocks) = sync_channel(QUEUE);
        let lost = Arc::new(AtomicBool::new(false));
        let flag = lost.clone();
        let stream = match supported.sample_format() {
            SampleFormat::F32 => build::<f32>(&device, config, send, flag),
            SampleFormat::I16 => build::<i16>(&device, config, send, flag),
            SampleFormat::I24 => build::<cpal::I24>(&device, config, send, flag),
            SampleFormat::I32 => build::<i32>(&device, config, send, flag),
            SampleFormat::U8 => build::<u8>(&device, config, send, flag),
            format => return Err(InputError::Other(format!("sample format {format}"))),
        }
        .map_err(open_error)?;
        stream.play().map_err(open_error)?;
        Ok(Box::new(Capture {
            queue: Queue { blocks, lost },
            config,
            _stream: stream,
        }))
    }

    fn devices(&self) -> Vec<String> {
        let devices = cpal::default_host().input_devices();
        devices.map_or_else(|_| Vec::new(), |all| all.filter_map(name_of).collect())
    }
}

fn name_of(device: cpal::Device) -> Option<String> {
    let description = device.description().ok()?;
    Some(description.name().to_owned())
}

fn find(name: Option<&str>) -> Result<cpal::Device, InputError> {
    let host = cpal::default_host();
    let device = match name {
        None => host.default_input_device(),
        Some(name) => host
            .input_devices()
            .map_err(open_error)?
            .find(|device| name_of(device.clone()).is_some_and(|found| found == name)),
    };
    device.ok_or(InputError::NoDevice)
}

fn build<T: SizedSample>(
    device: &cpal::Device,
    config: StreamConfig,
    blocks: SyncSender<Vec<f32>>,
    lost: Arc<AtomicBool>,
) -> Result<cpal::Stream, cpal::Error>
where
    f32: FromSample<T>,
{
    let gone = lost.clone();
    device.build_input_stream(
        config,
        move |data: &[T], _: &_| {
            // Perdido o microfone, o que ainda chega é de um aparelho trocado.
            if gone.load(Ordering::Acquire) {
                return;
            }
            let block = data.iter().map(|sample| sample.to_sample::<f32>());
            // Fila cheia é quem grava parado há 10 s: não há o que fazer aqui.
            let _ = blocks.try_send(block.collect());
        },
        move |error: cpal::Error| {
            if ends_stream(error.kind()) {
                lost.store(true, Ordering::Release);
            }
        },
        None,
    )
}

/// Se o erro encerra a gravação ou o que toca. Falha passageira não encerra,
/// nem a troca de aparelho que o driver refaz sozinho; no Windows ele não
/// refaz: o fluxo morre, e quem toca pode continuar de onde parou.
pub(crate) fn ends_stream(kind: ErrorKind) -> bool {
    !matches!(
        kind,
        ErrorKind::Xrun | ErrorKind::DeviceChanged | ErrorKind::RealtimeDenied
    )
}

pub(crate) fn open_error(error: cpal::Error) -> InputError {
    // No Windows, o microfone bloqueado chega como `BackendError` com o
    // E_ACCESSDENIED só na mensagem.
    let blocked = error
        .message()
        .is_some_and(|message| message.contains("(os error -2147024891)"));
    match error.kind() {
        ErrorKind::PermissionDenied => InputError::Denied,
        _ if blocked => InputError::Denied,
        ErrorKind::DeviceNotAvailable => InputError::NoDevice,
        _ => InputError::Other(error.to_string()),
    }
}

/// O que o driver entregou e o aviso de que o microfone se foi.
pub(crate) struct Queue {
    pub(crate) blocks: Receiver<Vec<f32>>,
    pub(crate) lost: Arc<AtomicBool>,
}

impl Queue {
    /// Como [`Stream::read`].
    pub(crate) fn read(&self, wait: Duration) -> Result<Vec<f32>, InputError> {
        // Perdido, não se espera som novo: só se esvazia a fila.
        if self.lost.load(Ordering::Acquire) {
            return self.blocks.try_recv().map_err(|_| InputError::Lost);
        }
        match self.blocks.recv_timeout(wait) {
            Ok(block) => Ok(block),
            Err(RecvTimeoutError::Timeout) => Ok(Vec::new()),
            Err(RecvTimeoutError::Disconnected) => Err(InputError::Lost),
        }
    }
}

struct Capture {
    queue: Queue,
    config: StreamConfig,
    _stream: cpal::Stream,
}

impl Stream for Capture {
    fn rate(&self) -> u32 {
        self.config.sample_rate
    }

    fn channels(&self) -> u16 {
        self.config.channels
    }

    fn read(&mut self, wait: Duration) -> Result<Vec<f32>, InputError> {
        self.queue.read(wait)
    }
}
