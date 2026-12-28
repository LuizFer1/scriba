use std::f32::consts::PI;

use super::frequency;
use crate::stretch::Stretch;

const RATE: u32 = 16_000;

/// Um segundo com 440 Hz à esquerda e 300 Hz à direita.
fn two_tones() -> Vec<f32> {
    let tone = |hz: f32, n: u32| (2. * PI * hz * n as f32 / RATE as f32).sin() * 0.5;
    (0..RATE)
        .flat_map(|n| [tone(440., n), tone(300., n)])
        .collect()
}

fn stretched(input: &[f32], speed: f32, block: usize) -> Vec<f32> {
    let mut stretch = Stretch::new(RATE, 2, speed);
    let mut out: Vec<f32> = input
        .chunks(block)
        .flat_map(|block| stretch.push(block.to_vec()))
        .collect();
    out.extend(stretch.finish());
    out
}

#[test]
fn at_normal_speed_the_samples_are_not_touched() {
    let input = two_tones();
    let mut stretch = Stretch::new(RATE, 2, 1.);
    assert_eq!(stretch.push(input.clone()), input);
    assert!(stretch.finish().is_empty());
}

#[test]
fn stereo_changes_length_and_keeps_each_tone() {
    let input = two_tones();
    for speed in [0.75, 1.25, 2.] {
        let out = stretched(&input, speed, 2_048);
        let frames = (RATE as f32 / speed).round() as usize;
        assert_eq!(out.len(), frames * 2, "{speed}");
        for (channel, hz) in [(0, 440.), (1, 300.)] {
            let side: Vec<f32> = out.iter().skip(channel).step_by(2).copied().collect();
            let heard = frequency(&side, RATE);
            assert!((heard - hz).abs() < 6., "{speed}: {heard} for {hz}");
        }
    }
}

#[test]
fn the_size_of_the_blocks_does_not_change_the_sound() {
    let input = two_tones();
    let whole = stretched(&input, 1.5, input.len());
    for block in [2, 334, 4_096] {
        assert_eq!(stretched(&input, 1.5, block), whole, "{block}");
    }
}

#[test]
fn a_sound_shorter_than_one_piece_still_comes_out() {
    let mut stretch = Stretch::new(RATE, 1, 2.);
    assert!(stretch.push(vec![0.5; 100]).is_empty());
    assert_eq!(stretch.finish().len(), 50);
}
