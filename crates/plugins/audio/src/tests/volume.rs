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
