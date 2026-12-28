//! O microfone de verdade, sem aparelho: a fila do driver e os erros do
//! `cpal`.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

use rodio::cpal::{Error, ErrorKind};
use scriba_shell::settings::SoundDevice;

use crate::input::{Queue, choices, ends_stream, open_error};
use crate::settings::offered;
use crate::testing::{DEVICE, DEVICE_ID};
use crate::{Device, InputError};

#[test]
fn a_lost_microphone_empties_the_queue_without_waiting() {
    let (send, blocks) = sync_channel(2);
    let lost = Arc::new(AtomicBool::new(true));
    let queue = Queue { blocks, lost };
    send.send(vec![0.1]).unwrap();
    send.send(vec![0.2]).unwrap();
    // O remetente segue vivo: o `cpal` continua no aparelho antigo.
    let wait = Duration::from_secs(20);
    let started = Instant::now();
    assert_eq!(queue.read(wait), Ok(vec![0.1]));
    assert_eq!(queue.read(wait), Ok(vec![0.2]));
    assert_eq!(queue.read(wait), Err(InputError::Lost));
    assert!(started.elapsed() < wait);
}

#[test]
fn a_blocked_or_missing_microphone_says_so() {
    let open = |kind, message| open_error(Error::with_message(kind, message));
    let denied = "Acesso negado. (os error -2147024891)";
    assert_eq!(open(ErrorKind::BackendError, denied), InputError::Denied);
    assert_eq!(open(ErrorKind::PermissionDenied, ""), InputError::Denied);
    assert_eq!(
        open(ErrorKind::DeviceNotAvailable, ""),
        InputError::NoDevice
    );
    let other = open(ErrorKind::BackendError, "outra falha");
    assert!(matches!(other, InputError::Other(_)), "{other:?}");
}

#[test]
fn only_a_real_failure_ends_the_recording() {
    use ErrorKind::*;
    for kind in [Xrun, DeviceChanged, RealtimeDenied] {
        assert!(!ends_stream(kind), "{kind:?}");
    }
    for kind in [DeviceNotAvailable, StreamInvalidated, BackendError] {
        assert!(ends_stream(kind), "{kind:?}");
    }
}

fn devices(all: &[(&str, &str)]) -> Vec<Device> {
    let device = |&(id, name): &(&str, &str)| Device {
        id: id.to_owned(),
        name: name.to_owned(),
    };
    all.iter().map(device).collect()
}

#[test]
fn each_device_is_offered_once_and_names_never_repeat() {
    let card = "HDA Intel PCH, ALC257 Analog";
    let alsa = devices(&[
        ("alsa:default", "Default Audio Device"),
        ("alsa:sysdefault:CARD=PCH", card),
        ("alsa:front:CARD=PCH,DEV=0", card),
        ("alsa:hw:CARD=PCH,DEV=0", card),
        ("alsa:plughw:CARD=PCH,DEV=0", card),
        ("alsa:hw:CARD=0,DEV=0", card),
        ("alsa:plughw:CARD=0,DEV=0", card),
    ]);
    let kept = devices(&[
        ("alsa:default", "Default Audio Device"),
        ("alsa:plughw:CARD=PCH,DEV=0", card),
    ]);
    assert_eq!(choices(alsa), kept);
    let twins = devices(&[("wasapi:a", "USB"), ("wasapi:b", "USB")]);
    let numbered = devices(&[("wasapi:a", "USB"), ("wasapi:b", "USB (2)")]);
    assert_eq!(choices(twins), numbered);
}

#[test]
fn a_pinned_microphone_out_of_the_list_keeps_its_name() {
    let pinned = SoundDevice {
        id: "alsa:plughw:CARD=Gone,DEV=0".to_owned(),
        name: "Microfone da mesa".to_owned(),
    };
    let labels = |listed: &[Device]| -> Vec<(String, String)> {
        let offered = offered(listed, Some(&pinned)).into_iter();
        let offered = offered.map(|(id, name)| (id.to_string(), name.to_string()));
        offered.skip(1).collect()
    };
    let kept = (pinned.id.clone(), pinned.name.clone());
    // Antes de o driver responder, e com o aparelho desligado.
    assert_eq!(labels(&[]), std::slice::from_ref(&kept));
    let listed = crate::testing::microphone().0.devices();
    let usb = (DEVICE_ID.to_owned(), DEVICE.to_owned());
    assert_eq!(labels(&listed), [usb, kept]);
    // Ligado, aparece uma vez só.
    let back = devices(&[(&pinned.id, &pinned.name)]);
    assert_eq!(labels(&back).len(), 1);
}
