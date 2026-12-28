//! Para onde vai o som: a interface que os testes imitam e a saída de verdade,
//! pelo `rodio`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use rodio::cpal;
use rodio::{ChannelCount, DeviceSinkBuilder, MixerDeviceSink, SampleRate, Source};

use crate::input::ends_stream;

/// O que o driver ainda segura depois de pedir o som: só então foi ouvido.
const LATENCY: Duration = Duration::from_millis(100);

pub trait Output: Send + Sync {
    /// Abre a saída para um som de `channels` canais a `rate`.
    fn open(&self, rate: u32, channels: u16) -> Result<Box<dyn Sink>, String>;
}

/// Uma saída aberta. Soltar cala, com o que estiver na fila.
pub trait Sink {
    /// Põe na fila um bloco com os canais intercalados.
    fn write(&mut self, block: Vec<f32>);
    /// Quadros que já saíram; erro se a saída sumiu.
    fn played(&self) -> Result<u64, String>;
}

/// A saída de som do sistema.
pub struct Speakers;

impl Output for Speakers {
    fn open(&self, rate: u32, channels: u16) -> Result<Box<dyn Sink>, String> {
        let (Some(hertz), Some(count)) = (SampleRate::new(rate), ChannelCount::new(channels))
        else {
            return Err(format!("{channels} channels at {rate} Hz"));
        };
        let lost = Arc::new(AtomicBool::new(false));
        let flag = lost.clone();
        let mut device = DeviceSinkBuilder::from_default_device()
            .map_err(|error| error.to_string())?
            .with_error_callback(move |error: cpal::Error| {
                if ends_stream(error.kind()) {
                    flag.store(true, Ordering::Release);
                }
            })
            .open_sink_or_fallback()
            .map_err(|error| error.to_string())?;
        device.log_on_drop(false);
        let (blocks, queue) = channel();
        let pulled = Arc::new(Pulled::default());
        device
            .mixer()
            .add(Queued::new(queue, pulled.clone(), count, hertz));
        let channels = u64::from(channels);
        let latency = LATENCY.as_millis() as u64 * u64::from(rate) / 1000 * channels;
        Ok(Box::new(Speaker {
            _device: device,
            blocks,
            pulled,
            lost,
            channels,
            latency,
        }))
    }
}

struct Speaker {
    _device: MixerDeviceSink,
    blocks: Sender<Vec<f32>>,
    pulled: Arc<Pulled>,
    lost: Arc<AtomicBool>,
    channels: u64,
    latency: u64,
}

impl Sink for Speaker {
    fn write(&mut self, block: Vec<f32>) {
        // O outro lado vive enquanto o aparelho estiver aberto.
        let _ = self.blocks.send(block);
    }

    fn played(&self) -> Result<u64, String> {
        if self.lost.load(Ordering::Acquire) {
            return Err("the output device is gone".into());
        }
        Ok(self.pulled.heard(self.latency) / self.channels)
    }
}

/// O que o driver já pediu: as amostras de som e o silêncio depois da última.
#[derive(Default)]
pub(crate) struct Pulled {
    sound: AtomicU64,
    silence: AtomicU64,
    heard: AtomicU64,
}

impl Pulled {
    fn count(&self, sound: bool) {
        if sound {
            // Uma falta de dados no meio não é som que saiu.
            self.silence.store(0, Ordering::Relaxed);
            self.sound.fetch_add(1, Ordering::Release);
        } else {
            self.silence.fetch_add(1, Ordering::Release);
        }
    }

    /// Amostras de som que já passaram pelos `latency` do driver; o silêncio
    /// do fim só serve para empurrar as últimas. Nunca anda para trás.
    pub(crate) fn heard(&self, latency: u64) -> u64 {
        // Nesta ordem, ler no meio de uma contagem só dá a menos.
        let sound = self.sound.load(Ordering::Acquire);
        let silence = self.silence.load(Ordering::Acquire);
        let heard = (sound + silence).saturating_sub(latency).min(sound);
        self.heard.fetch_max(heard, Ordering::Relaxed).max(heard)
    }
}

/// A fila como o `rodio` a quer: sem fim, com silêncio quando não há bloco.
pub(crate) struct Queued {
    blocks: Receiver<Vec<f32>>,
    block: std::vec::IntoIter<f32>,
    /// Silêncio que falta para fechar o quadro: um quadro pela metade
    /// trocaria os canais.
    silence: u16,
    pulled: Arc<Pulled>,
    channels: ChannelCount,
    rate: SampleRate,
}

impl Queued {
    pub(crate) fn new(
        blocks: Receiver<Vec<f32>>,
        pulled: Arc<Pulled>,
        channels: ChannelCount,
        rate: SampleRate,
    ) -> Self {
        Self {
            blocks,
            block: Vec::new().into_iter(),
            silence: 0,
            pulled,
            channels,
            rate,
        }
    }

    /// A próxima amostra de som, ou `None` se é hora de silêncio.
    fn sound(&mut self) -> Option<f32> {
        loop {
            if self.silence > 0 {
                self.silence -= 1;
                return None;
            }
            if let Some(sample) = self.block.next() {
                return Some(sample);
            }
            match self.blocks.try_recv() {
                Ok(block) => self.block = block.into_iter(),
                Err(_) => self.silence = self.channels.get(),
            }
        }
    }
}

impl Iterator for Queued {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let sound = self.sound();
        self.pulled.count(sound.is_some());
        Some(sound.unwrap_or(0.))
    }
}

impl Source for Queued {
    fn current_span_len(&self) -> Option<usize> {
        None
    }

    fn channels(&self) -> ChannelCount {
        self.channels
    }

    fn sample_rate(&self) -> SampleRate {
        self.rate
    }

    fn total_duration(&self) -> Option<Duration> {
        None
    }
}
