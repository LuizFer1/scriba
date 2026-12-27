//! As cores do arquivo, como vão para o SVG, nos dois temas.

use std::str::FromStr;

use svgtypes::Color;

use super::Theme;

/// O filtro do tema escuro do Excalidraw: `invert(93%) hue-rotate(180deg)`.
fn darkened([red, green, blue]: [u8; 3]) -> [u8; 3] {
    let invert = |value: u8| (f64::from(value) * 0.07 + f64::from(255 - value) * 0.93).round();
    let [r, g, b] = [red, green, blue].map(|value| invert(value) / 255.);
    // A matriz do `hue-rotate` para 180 graus.
    let channel =
        |x: f64, y: f64, z: f64| ((r * x + g * y + b * z).clamp(0., 1.) * 255.).round() as u8;
    [
        channel(-0.574, 1.43, 0.144),
        channel(0.426, 0.43, 0.144),
        channel(0.426, 1.43, -0.856),
    ]
}

/// A cor pronta para um atributo. `None` para transparente e para o que não é
/// cor: nenhum texto do arquivo chega ao SVG como veio.
pub(super) fn color(css: &str, theme: Theme) -> Option<String> {
    let color = Color::from_str(css.trim()).ok()?;
    if color.alpha == 0 {
        return None;
    }
    let mut rgb = [color.red, color.green, color.blue];
    if theme == Theme::Dark {
        rgb = darkened(rgb);
    }
    let [r, g, b] = rgb;
    let alpha = match color.alpha {
        255 => String::new(),
        alpha => format!("{alpha:02x}"),
    };
    Some(format!("#{r:02x}{g:02x}{b:02x}{alpha}"))
}
