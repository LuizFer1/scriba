use std::f32::consts::PI;

use super::strength;
use crate::resample::Resampler;

fn sine(tone: f32, rate: usize) -> Vec<f32> {
    (0..rate)
        .map(|n| (2. * PI * tone * n as f32 / rate as f32).sin() * 0.5)
        .collect()
}

fn whole(input: &[f32], from: usize) -> Vec<f32> {
    let mut resampler = Resampler::new(from, 16_000);
    let mut out = resampler.push(input);
    out.extend(resampler.finish());
    out
}

#[test]
fn blocks_give_the_same_sound_as_one_piece() {
    let input = sine(440., 44_100);
    let mut resampler = Resampler::new(44_100, 16_000);
    let mut out = Vec::new();
    let mut rest = input.as_slice();
    for size in [1, 7, 441, 1023, 3].into_iter().cycle() {
        if rest.is_empty() {
            break;
        }
        let (block, after) = rest.split_at(size.min(rest.len()));
        out.extend(resampler.push(block));
        rest = after;
    }
    out.extend(resampler.finish());
    assert_eq!(out.len(), 16_000);
    assert_eq!(out, whole(&input, 44_100));
}

#[test]
fn keeps_the_voice_and_drops_what_would_alias() {
    let rms = |s: &[f32]| (s.iter().map(|s| s * s).sum::<f32>() / s.len() as f32).sqrt();
    let level = rms(&sine(440., 48_000));
    for tone in [440., 3_000., 7_000.] {
        let out = rms(&whole(&sine(tone, 48_000), 48_000));
        assert!((out - level).abs() < level * 0.05, "{tone}: {out}");
    }
    for tone in [9_000., 12_000., 15_000.] {
        let out = rms(&whole(&sine(tone, 48_000), 48_000));
        assert!(out < level * 0.01, "{tone}: {out}");
    }
}

#[test]
fn a_higher_rate_does_not_mirror_the_voice() {
    // A 8 kHz, a cópia espelhada de 2 kHz cairia em 6 kHz.
    let out = whole(&sine(2_000., 8_000), 8_000);
    assert_eq!(out.len(), 16_000);
    let voice = strength(&out, 16_000, 2_000.);
    assert!((voice - 0.5).abs() < 0.02, "{voice}");
    let mirrored = strength(&out, 16_000, 6_000.);
    assert!(mirrored < 0.005, "{mirrored}");
}
