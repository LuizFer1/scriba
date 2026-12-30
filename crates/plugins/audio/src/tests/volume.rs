use crate::computer::front;
use crate::volume::gain;

#[test]
fn only_the_volume_that_windows_applies_is_undone() {
    // Os números medidos: 18% numa saída sem volume próprio.
    let heard = 0.03 * 10f32.powf(-25.94 / 20.);
    assert!((heard * gain(-25.94, 0) - 0.03).abs() < 1e-5);
    assert_eq!(gain(0., 0), 1.);
    // Volume, mudo e medidor no aparelho; só o volume conta.
    assert_eq!(gain(-7.6, 7), 1.);
    assert!(gain(-7.6, 6) > 2.);
}

#[test]
fn voices_in_two_of_many_channels_are_not_lowered() {
    // Até 2 canais, a média já é a voz; em 6, ela seria um terço.
    assert_eq!([1, 2, 6, 8].map(front), [1., 1., 3., 4.]);
}
