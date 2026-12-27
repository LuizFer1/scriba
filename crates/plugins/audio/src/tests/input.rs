//! O microfone de verdade, sem aparelho: a fila do driver e os erros do
//! `cpal`.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

use rodio::cpal::{Error, ErrorKind};

use crate::input::{Queue, choices, ends_stream, open_error};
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
