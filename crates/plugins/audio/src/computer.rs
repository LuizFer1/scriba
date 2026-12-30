//! O som que sai do computador, como mais uma entrada. No Windows, abrir uma
//! saída para ouvir liga o *loopback*: chega uma cópia do que ela toca, e nada
//! enquanto nada toca.

use std::time::{Duration, Instant};

use rodio::cpal::traits::{DeviceTrait, HostTrait};
use rodio::cpal::{self, DeviceId};

use crate::input::{Device, Input, InputError, Stream, capture, find, list, open_error};
use crate::volume::Volume;

/// Quanto silêncio leva a conferir se a saída ainda existe.
const CHECK: Duration = Duration::from_secs(2);

/// As saídas de som do computador.
pub struct ComputerSound;

impl Input for ComputerSound {
    fn open(&self, id: Option<&str>) -> Result<Box<dyn Stream>, InputError> {
        let host = cpal::default_host();
        let device = match id {
            Some(id) => find(id, host.output_devices())?,
            None => host.default_output_device().ok_or(InputError::NoDevice)?,
        };
        let found = device.id().map_err(open_error)?;
        Ok(Box::new(Heard {
            stream: capture(&device, device.default_output_config(), id.is_some())?,
            volume: Volume::of(&found),
            id: found,
            checked: Instant::now(),
        }))
    }

    fn devices(&self) -> Vec<Device> {
        list(cpal::default_host().output_devices())
    }
}

/// Por quanto multiplicar o som de uma saída de `channels` canais, que depois
/// viram um só pela média: as vozes tocam apenas nos dois da frente.
pub(crate) fn front(channels: u16) -> f32 {
    f32::from(channels.max(2)) / 2.
}

/// Uma saída que se ouve, com o volume do Windows desfeito.
struct Heard {
    stream: Box<dyn Stream>,
    volume: Volume,
    id: DeviceId,
    /// Quando se soube pela última vez que ela existe.
    checked: Instant,
}

impl Stream for Heard {
    fn rate(&self) -> u32 {
        self.stream.rate()
    }

    fn channels(&self) -> u16 {
        self.stream.channels()
    }

    fn read(&mut self, wait: Duration) -> Result<Vec<f32>, InputError> {
        let mut block = self.stream.read(wait)?;
        if !block.is_empty() {
            self.checked = Instant::now();
            let gain = self.volume.undo() * front(self.channels());
            block.iter_mut().for_each(|sample| *sample *= gain);
        } else if self.checked.elapsed() >= CHECK {
            // Desligada, ela pode só se calar, como se nada tocasse.
            let id = self.id.to_string();
            find(&id, cpal::default_host().output_devices()).map_err(|_| InputError::Lost)?;
            self.checked = Instant::now();
        }
        Ok(block)
    }
}
