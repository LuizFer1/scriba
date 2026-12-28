//! O volume do Windows. Quando é o próprio Windows que abaixa o som, a cópia
//! que se ouve de uma saída já vem baixa: em 18%, as vozes chegariam 26 dB
//! abaixo da do microfone. Aqui isso é desfeito.

use rodio::cpal::DeviceId;

/// O bit de `QueryHardwareSupport` que diz que quem abaixa o som é o aparelho.
const IN_HARDWARE: u32 = 1;

/// Por quanto multiplicar o que se ouviu, com o volume em `decibels` e o que
/// `hardware` diz que o aparelho faz sozinho.
pub(crate) fn gain(decibels: f32, hardware: u32) -> f32 {
    if hardware & IN_HARDWARE != 0 {
        return 1.;
    }
    10f32.powf(-decibels / 20.)
}

#[cfg(windows)]
pub(crate) struct Volume(Option<windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume>);

#[cfg(windows)]
impl Volume {
    /// O da saída `id`, aberta nesta mesma thread.
    pub(crate) fn of(id: &DeviceId) -> Self {
        use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
        use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
        use windows::core::HSTRING;

        let id = id.to_string();
        let id = HSTRING::from(id.strip_prefix("wasapi:").unwrap_or(&id));
        // SAFETY: o `cpal` já iniciou o COM nesta thread, e só nela o que se
        // cria aqui é usado e solto.
        let endpoint = unsafe {
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .and_then(|all| all.GetDevice(&id))
                .and_then(|device| device.Activate(CLSCTX_ALL, None))
        };
        Self(endpoint.ok())
    }

    /// Como [`gain`], com o volume de agora; sem saber dele, não mexe no som.
    pub(crate) fn undo(&self) -> f32 {
        let now = self.0.as_ref().and_then(|endpoint| {
            // SAFETY: como em `of`; as duas só leem.
            unsafe {
                let decibels = endpoint.GetMasterVolumeLevel().ok()?;
                Some(gain(decibels, endpoint.QueryHardwareSupport().ok()?))
            }
        });
        now.unwrap_or(1.)
    }
}

/// Fora do Windows não se ouve o som do computador.
#[cfg(not(windows))]
pub(crate) struct Volume;

#[cfg(not(windows))]
impl Volume {
    pub(crate) fn of(_: &DeviceId) -> Self {
        Self
    }

    pub(crate) fn undo(&self) -> f32 {
        gain(0., IN_HARDWARE)
    }
}
