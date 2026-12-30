//! De onde vem o som: a interface que os testes imitam e o microfone de
//! verdade, pelo `cpal`. O do `rodio` não serve: guarda só 100 ms e desiste
//! da gravação em qualquer aviso. O som do computador está em
//! [`crate::computer`].

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::Duration;

use rodio::cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use rodio::cpal::{
    self, ErrorKind, FromSample, SampleFormat, SizedSample, StreamConfig, SupportedStreamConfig,
};

/// Blocos na fila entre o driver e quem grava: uns 30 s.
pub(crate) const QUEUE: usize = 3000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputError {
    /// Nenhum aparelho.
    NoDevice,
    /// O escolhido nas configurações não está ligado.
    Unplugged,
    /// O sistema não deixa usar o aparelho.
    Denied,
    /// Parou no meio.
    Lost,
    Other(String),
}

/// Um aparelho que se pode escolher.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    /// O que se guarda e com que se abre.
    pub id: String,
    /// O que se mostra.
    pub name: String,
}

pub trait Input: Send + Sync {
    /// Abre o aparelho de identificador `device`, ou o do sistema.
    fn open(&self, device: Option<&str>) -> Result<Box<dyn Stream>, InputError>;
    /// Os aparelhos que [`Self::open`] aceita; vazio se não dá para listar.
    fn devices(&self) -> Vec<Device> {
        Vec::new()
    }
}

/// Um aparelho aberto. Soltar fecha.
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
    fn open(&self, id: Option<&str>) -> Result<Box<dyn Stream>, InputError> {
        let host = cpal::default_host();
        let device = match id {
            Some(id) => find(id, host.input_devices())?,
            None => host.default_input_device().ok_or(InputError::NoDevice)?,
        };
        capture(&device, device.default_input_config(), id.is_some())
    }

    fn devices(&self) -> Vec<Device> {
        list(cpal::default_host().input_devices())
    }
}

/// Abre `device`, `chosen` nas configurações ou o do sistema, com o som como
/// ele o entrega.
pub(crate) fn capture(
    device: &cpal::Device,
    supported: Result<SupportedStreamConfig, cpal::Error>,
    chosen: bool,
) -> Result<Box<dyn Stream>, InputError> {
    // O escolhido pode sumir entre ser achado e ser aberto.
    let failed = |error| match open_error(error) {
        InputError::NoDevice if chosen => InputError::Unplugged,
        error => error,
    };
    let supported = supported.map_err(failed)?;
    let config = supported.config();
    let (send, blocks) = sync_channel(QUEUE);
    let lost = Arc::new(AtomicBool::new(false));
    let flag = lost.clone();
    let stream = match supported.sample_format() {
        SampleFormat::F32 => build::<f32>(device, config, send, flag),
        SampleFormat::I16 => build::<i16>(device, config, send, flag),
        SampleFormat::I24 => build::<cpal::I24>(device, config, send, flag),
        SampleFormat::I32 => build::<i32>(device, config, send, flag),
        SampleFormat::U8 => build::<u8>(device, config, send, flag),
        format => return Err(InputError::Other(format!("sample format {format}"))),
    }
    .map_err(failed)?;
    stream.play().map_err(failed)?;
    Ok(Box::new(Capture {
        queue: Queue { blocks, lost },
        config,
        _stream: stream,
    }))
}

type Found<I> = Result<I, cpal::Error>;

/// Uma opção para cada um de `found`.
pub(crate) fn list(found: Found<impl Iterator<Item = cpal::Device>>) -> Vec<Device> {
    found.map_or_else(
        |_| Vec::new(),
        |all| choices(all.filter_map(listed).collect()),
    )
}

/// O aparelho `id`, se está entre `found`.
pub(crate) fn find(
    id: &str,
    found: Found<impl Iterator<Item = cpal::Device>>,
) -> Result<cpal::Device, InputError> {
    let mut all = found.map_err(open_error)?;
    let found = all.find(|device| device.id().is_ok_and(|found| found.to_string() == id));
    found.ok_or(InputError::Unplugged)
}

fn listed(device: cpal::Device) -> Option<Device> {
    let id = device.id().ok()?.to_string();
    // O `cpal` entra em pânico com um aparelho que some enquanto é descrito.
    let described = catch_unwind(AssertUnwindSafe(|| device.description()));
    let name = described.ok()?.ok()?.name().to_owned();
    Some(Device { id, name })
}

/// Uma opção por aparelho. O ALSA lista o mesmo várias vezes com o mesmo nome
/// (`sysdefault`, `front`, `hw`, `plughw`): fica o `plughw`, que converte taxa
/// e formato, e de preferência o que leva o nome da placa, que não muda quando
/// a ordem das placas muda. Aparelhos diferentes de mesmo nome são numerados.
pub(crate) fn choices(all: Vec<Device>) -> Vec<Device> {
    let card = |device: &Device| {
        let card = device.id.strip_prefix("alsa:plughw:CARD=")?;
        Some(card.starts_with(|first: char| first.is_ascii_digit()))
    };
    let mut kept: Vec<Device> = all
        .iter()
        .filter(|device| {
            let mut same = all.iter().filter(|other| other.name == device.name);
            let first = same.find_map(card);
            first.is_none() || card(device) == first
        })
        .cloned()
        .collect();
    let names: Vec<String> = kept.iter().map(|device| device.name.clone()).collect();
    for (at, device) in kept.iter_mut().enumerate() {
        let before = names[..at].iter().filter(|name| **name == device.name);
        let number = before.count() + 1;
        if number > 1 {
            device.name = format!("{} ({number})", device.name);
        }
    }
    kept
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
            // Perdido o aparelho, o que ainda chega é de outro.
            if gone.load(Ordering::Acquire) {
                return;
            }
            let block = data.iter().map(|sample| sample.to_sample::<f32>());
            // Fila cheia é quem grava parado há 30 s: não há o que fazer aqui.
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

/// O que o driver entregou e o aviso de que o aparelho se foi.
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
