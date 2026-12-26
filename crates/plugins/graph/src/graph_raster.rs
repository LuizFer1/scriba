//! Linhas e discos com suavização num bitmap, para o grafo.
//!
//! Pintar milhares de arestas como caminhos custa dezenas de milissegundos
//! por quadro; desenhadas aqui, o deslocamento só move uma imagem pronta.

/// Cor sem alfa pré-multiplicado.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

pub struct Raster {
    width: usize,
    height: usize,
    /// BGRA, como o gpui espera, linha a linha.
    pixels: Vec<u8>,
}

impl Raster {
    pub fn new(width: u32, height: u32) -> Self {
        let (width, height) = (width as usize, height as usize);
        Self {
            width,
            height,
            pixels: vec![0; width * height * 4],
        }
    }

    pub fn size(&self) -> (u32, u32) {
        (self.width as u32, self.height as u32)
    }

    pub fn into_pixels(self) -> Vec<u8> {
        self.pixels
    }

    /// `[b, g, r, a]` do ponto, para testes.
    pub fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let at = (y * self.width + x) * 4;
        std::array::from_fn(|i| self.pixels[at + i])
    }

    /// Compõe `color` sobre o ponto com a fração `coverage` dele coberta. Em
    /// inteiros: este é o laço mais quente do grafo.
    #[inline]
    fn blend(&mut self, x: usize, y: usize, color: Color, coverage: f32) {
        // A soma de meio faz o truncamento arredondar sem chamar a libm.
        let source = (f32::from(color.a) * coverage + 0.5) as u32;
        if source == 0 {
            return;
        }
        let at = (y * self.width + x) * 4;
        let Some(pixel) = self.pixels.get_mut(at..at + 4) else {
            return;
        };
        let source = source.min(255);
        if pixel[3] == 0 || source == 255 {
            pixel.copy_from_slice(&[color.b, color.g, color.r, source as u8]);
            return;
        }
        let under = (u32::from(pixel[3]) * (255 - source) + 127) / 255;
        let alpha = source + under;
        for (channel, value) in [color.b, color.g, color.r].into_iter().enumerate() {
            let mixed = u32::from(value) * source + u32::from(pixel[channel]) * under;
            pixel[channel] = ((mixed + alpha / 2) / alpha) as u8;
        }
        pixel[3] = alpha as u8;
    }

    /// Segmento de `a` a `b`. Com `dash = (cheio, vazio)`, tracejado.
    pub fn line(
        &mut self,
        a: (f32, f32),
        b: (f32, f32),
        width: f32,
        color: Color,
        dash: Option<(f32, f32)>,
    ) {
        if ![a.0, a.1, b.0, b.1, width].iter().all(|v| v.is_finite()) {
            return;
        }
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx.hypot(dy);
        if length < 0.001 {
            return;
        }
        // Anda pelo eixo maior; no menor, só a faixa que a linha cobre.
        let steep = dy.abs() > dx.abs();
        let flip = |x: f32, y: f32| if steep { (y, x) } else { (x, y) };
        let (mut from, mut to) = (flip(a.0, a.1), flip(b.0, b.1));
        if from.0 > to.0 {
            std::mem::swap(&mut from, &mut to);
        }
        let (major_limit, minor_limit) = if steep {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        };
        let slope = (to.1 - from.1) / (to.0 - from.0).max(0.001);
        // Quanto a faixa se alarga no eixo menor por causa da inclinação.
        let stretch = (1. + slope * slope).sqrt();
        let shrink = stretch.recip();
        let half = width / 2.;
        let reach = (half + 0.5) * stretch;
        // Só o trecho que passa dentro do bitmap: numa rede densa e ampliada a
        // maior parte das arestas longas passa por fora.
        let (mut low_end, mut high_end) = (from.0, to.0);
        let (below, above) = (-reach, minor_limit as f32 + reach);
        if slope.abs() < 1e-6 {
            if from.1 < below || from.1 > above {
                return;
            }
        } else {
            let at = |minor: f32| from.0 + (minor - from.1) / slope;
            let (a, b) = (at(below), at(above));
            low_end = low_end.max(a.min(b));
            high_end = high_end.min(a.max(b));
            if low_end > high_end {
                return;
            }
        }
        let first = (low_end - 0.5).floor().max(0.) as usize;
        let last = (high_end + 0.5).ceil().min(major_limit as f32);
        let mut major = first;
        while (major as f32) < last {
            let center = major as f32 + 0.5;
            let along = center.clamp(from.0, to.0);
            let on_line = from.1 + slope * (along - from.0);
            // Truncar um número não negativo já é o piso; o teto vem do `+ 1`.
            let low = (on_line - reach).max(0.) as usize;
            let high = ((on_line + reach).max(-1.) + 1.) as usize;
            let mut minor = low;
            while minor < high.min(minor_limit) {
                let off = (minor as f32 + 0.5 - on_line).abs() * shrink;
                let mut coverage = (half + 0.5 - off).clamp(0., 1.);
                if let Some((on, gap)) = dash {
                    // Distância desde `a`, para o traço não depender do sentido.
                    let (x, y) = flip(center, minor as f32 + 0.5);
                    let travelled = ((x - a.0) * dx + (y - a.1) * dy) / length;
                    if travelled.rem_euclid(on + gap) > on {
                        coverage = 0.;
                    }
                }
                let (x, y) = if steep {
                    (minor, major)
                } else {
                    (major, minor)
                };
                self.blend(x, y, color, coverage);
                minor += 1;
            }
            major += 1;
        }
    }

    /// Disco cheio; com `ring`, uma borda dessa cor e largura por fora.
    pub fn disc(
        &mut self,
        center: (f32, f32),
        radius: f32,
        fill: Color,
        ring: Option<(Color, f32)>,
    ) {
        let outer = radius + ring.map_or(0., |(_, width)| width);
        if ![center.0, center.1, outer].iter().all(|v| v.is_finite()) {
            return;
        }
        let left = (center.0 - outer - 1.).floor().max(0.) as usize;
        let right = (center.0 + outer + 1.).ceil().min(self.width as f32);
        let top = (center.1 - outer - 1.).floor().max(0.) as usize;
        let bottom = (center.1 + outer + 1.).ceil().min(self.height as f32);
        let mut y = top;
        while (y as f32) < bottom {
            let mut x = left;
            while (x as f32) < right {
                let distance = (x as f32 + 0.5 - center.0).hypot(y as f32 + 0.5 - center.1);
                let inside = (radius + 0.5 - distance).clamp(0., 1.);
                self.blend(x, y, fill, inside);
                if let Some((color, _)) = ring {
                    let band = (outer + 0.5 - distance).clamp(0., 1.) - inside;
                    self.blend(x, y, color, band);
                }
                x += 1;
            }
            y += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RED: Color = Color {
        r: 255,
        g: 0,
        b: 0,
        a: 255,
    };

    #[test]
    fn lines_cover_the_pixels_they_cross_in_any_direction() {
        for (a, b, hit, miss) in [
            ((0., 5.5), (10., 5.5), (4, 5), (4, 8)),
            ((5.5, 10.), (5.5, 0.), (5, 4), (8, 4)),
            ((10., 10.), (0., 0.), (5, 5), (8, 1)),
        ] {
            let mut raster = Raster::new(10, 10);
            raster.line(a, b, 1., RED, None);
            assert_eq!(raster.pixel(hit.0, hit.1)[2], 255, "{a:?}{b:?}");
            assert!(raster.pixel(hit.0, hit.1)[3] > 150, "{a:?}{b:?}");
            assert_eq!(raster.pixel(miss.0, miss.1), [0; 4], "{a:?}{b:?}");
        }
    }

    #[test]
    fn dashes_leave_gaps() {
        let mut raster = Raster::new(40, 3);
        raster.line((0., 1.5), (40., 1.5), 1., RED, Some((5., 5.)));
        assert_eq!(raster.pixel(2, 1)[3], 255);
        assert_eq!(raster.pixel(7, 1)[3], 0);
        assert_eq!(raster.pixel(12, 1)[3], 255);
    }

    #[test]
    fn discs_have_a_fill_and_a_ring() {
        let green = Color {
            r: 0,
            g: 255,
            ..RED
        };
        let mut raster = Raster::new(20, 20);
        raster.disc((10., 10.), 4., RED, Some((green, 2.)));
        assert_eq!(raster.pixel(10, 10), [0, 0, 255, 255]);
        assert_eq!(raster.pixel(15, 10)[1], 255);
        assert_eq!(raster.pixel(19, 19), [0; 4]);
    }

    #[test]
    fn a_line_from_far_outside_draws_the_same_part_inside() {
        // O mesmo traço num bitmap grande e num recorte dele.
        for (a, b) in [
            ((-80., -23.), (90., 61.)),
            ((13., -200.), (21., 200.)),
            ((-60., 37.), (70., 2.)),
        ] {
            let mut whole = Raster::new(40, 40);
            whole.line(a, b, 1.5, RED, Some((6., 3.)));
            let mut part = Raster::new(10, 10);
            let moved = |p: (f32, f32)| (p.0 - 12., p.1 - 18.);
            part.line(moved(a), moved(b), 1.5, RED, Some((6., 3.)));
            for y in 0..10 {
                for x in 0..10 {
                    let (inside, full) = (part.pixel(x, y)[3], whole.pixel(x + 12, y + 18)[3]);
                    assert!(inside.abs_diff(full) <= 2, "{a:?}{b:?} em {x},{y}");
                }
            }
        }
    }

    #[test]
    fn nothing_outside_the_bitmap_or_not_finite_breaks_it() {
        let mut raster = Raster::new(8, 8);
        raster.line((-1e9, -1e9), (1e9, 1e9), 2., RED, None);
        raster.line((-50., 4.), (-40., 4.), 2., RED, None);
        raster.line((f32::NAN, 0.), (4., 4.), 2., RED, None);
        raster.line((3., 3.), (3., 3.), 2., RED, Some((2., 2.)));
        raster.disc((f32::INFINITY, 0.), 3., RED, None);
        raster.disc((-100., -100.), 3., RED, None);
        let mut empty = Raster::new(0, 0);
        empty.line((0., 0.), (5., 5.), 1., RED, None);
        empty.disc((0., 0.), 5., RED, None);
        assert!(empty.into_pixels().is_empty());
    }
}
