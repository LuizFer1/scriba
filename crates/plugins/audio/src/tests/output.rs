//! A fila da saída de verdade, sem aparelho.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::channel;

use rodio::{ChannelCount, SampleRate};

use crate::output::Queued;

#[test]
fn an_empty_queue_plays_whole_frames_of_silence() {
    let (send, blocks) = channel();
    let pulled = Arc::new(AtomicU64::new(0));
    let stereo = ChannelCount::new(2).unwrap();
    let rate = SampleRate::new(8_000).unwrap();
    let mut queued = Queued::new(blocks, pulled.clone(), stereo, rate);
    // O bloco chega no meio de um quadro de silêncio, que não conta.
    assert_eq!(queued.next(), Some(0.));
    send.send(vec![0.1, 0.2]).unwrap();
    let next: Vec<f32> = queued.by_ref().take(3).collect();
    assert_eq!(next, [0., 0.1, 0.2]);
    assert_eq!(pulled.load(Ordering::Relaxed), 2);
    // Depois do primeiro som, o silêncio também passa o tempo.
    assert_eq!(queued.next(), Some(0.));
    assert_eq!(pulled.load(Ordering::Relaxed), 3);
    drop(send);
    assert_eq!(queued.next(), Some(0.));
}
