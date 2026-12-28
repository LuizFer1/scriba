//! A fila da saída de verdade, sem aparelho.

use std::sync::Arc;
use std::sync::mpsc::channel;

use rodio::{ChannelCount, SampleRate};

use crate::output::{Pulled, Queued};

#[test]
fn an_empty_queue_plays_whole_frames_of_silence() {
    let (send, blocks) = channel();
    let pulled = Arc::new(Pulled::default());
    let stereo = ChannelCount::new(2).unwrap();
    let rate = SampleRate::new(8_000).unwrap();
    let mut queued = Queued::new(blocks, pulled.clone(), stereo, rate);
    // O bloco chega no meio de um quadro de silêncio, que não conta.
    assert_eq!(queued.next(), Some(0.));
    send.send(vec![0.1, 0.2]).unwrap();
    let next: Vec<f32> = queued.by_ref().take(3).collect();
    assert_eq!(next, [0., 0.1, 0.2]);
    assert_eq!(pulled.heard(1), 1);
    // Depois do som, o silêncio passa pelo atraso do driver.
    assert_eq!(queued.next(), Some(0.));
    assert_eq!(pulled.heard(1), 2);
    drop(send);
    assert_eq!(queued.next(), Some(0.));
}

#[test]
fn a_gap_in_the_middle_is_not_counted_as_sound() {
    let (send, blocks) = channel();
    let pulled = Arc::new(Pulled::default());
    let mono = ChannelCount::new(1).unwrap();
    let rate = SampleRate::new(8_000).unwrap();
    let mut queued = Queued::new(blocks, pulled.clone(), mono, rate);
    let mut pull = |samples| {
        queued.by_ref().take(samples).for_each(drop);
        pulled.heard(4)
    };
    send.send(vec![0.5; 10]).unwrap();
    assert_eq!(pull(10), 6);
    // Uma falta de dados maior que o atraso: sai o que faltava, e só.
    assert_eq!(pull(20), 10);
    send.send(vec![0.5; 10]).unwrap();
    // O que o driver ainda não pediu não saiu.
    assert_eq!(pull(0), 10);
    // O som volta: a contagem não recua nem guarda o silêncio.
    assert_eq!(pull(1), 10);
    assert_eq!(pull(9), 16);
    // O fim só é dado depois de tudo ter saído.
    assert_eq!(pull(3), 19);
    assert_eq!(pull(1), 20);
    assert_eq!(pull(100), 20);
}
