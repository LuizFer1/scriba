//! Onde a vista está sobre a cena: um zoom e um deslocamento. Sem janela.
//! Um ponto da cena aparece em `ponto * zoom + pan`, a partir do canto da área.

use crate::paint::Rect;

pub const MIN_ZOOM: f64 = 0.1;
pub const MAX_ZOOM: f64 = 30.;
/// Quanto um toque em mais ou menos muda o zoom.
pub const ZOOM_STEP: f64 = 1.2;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub zoom: f64,
    pub pan: [f64; 2],
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            zoom: 1.,
            pan: [0., 0.],
        }
    }
}

impl Camera {
    /// Mostra `area` inteira no meio de uma vista de `size`, sem passar de 100%.
    /// `bars` é o que as barras cobrem no alto e embaixo.
    pub fn fit(area: Rect, size: [f64; 2], [top, bottom]: [f64; 2]) -> Self {
        let free = (size[1] - top - bottom).max(1.);
        let zoom = (size[0] / area.width).min(free / area.height);
        let zoom = zoom.min(1.).clamp(MIN_ZOOM, MAX_ZOOM);
        let middle = [area.x + area.width / 2., area.y + area.height / 2.];
        Self {
            zoom,
            pan: [
                size[0] / 2. - middle[0] * zoom,
                top + free / 2. - middle[1] * zoom,
            ],
        }
    }

    pub fn to_scene(&self, at: [f64; 2]) -> [f64; 2] {
        [
            (at[0] - self.pan[0]) / self.zoom,
            (at[1] - self.pan[1]) / self.zoom,
        ]
    }

    /// O retângulo da tela, a partir do canto da área, que `rect` da cena ocupa.
    pub fn to_screen(&self, rect: Rect) -> Rect {
        Rect {
            x: rect.x * self.zoom + self.pan[0],
            y: rect.y * self.zoom + self.pan[1],
            width: rect.width * self.zoom,
            height: rect.height * self.zoom,
        }
    }

    /// A parte da cena que uma vista de `size` mostra.
    pub fn visible(&self, size: [f64; 2]) -> Rect {
        let [x, y] = self.to_scene([0., 0.]);
        Rect {
            x,
            y,
            width: size[0] / self.zoom,
            height: size[1] / self.zoom,
        }
    }

    pub fn pan_by(&mut self, delta: [f64; 2]) {
        self.pan = [self.pan[0] + delta[0], self.pan[1] + delta[1]];
    }

    /// Troca o zoom sem tirar do lugar o ponto da cena que está em `at`.
    pub fn zoom_to(&mut self, zoom: f64, at: [f64; 2]) {
        let fixed = self.to_scene(at);
        self.zoom = zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        self.pan = [at[0] - fixed[0] * self.zoom, at[1] - fixed[1] * self.zoom];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let mut camera = Camera {
            zoom: 0.7,
            pan: [40., -15.],
        };
        let pointer = [320., 210.];
        let under = camera.to_scene(pointer);
        for zoom in [2.5, 0.1, 30., 1.] {
            camera.zoom_to(zoom, pointer);
            assert_eq!(camera.zoom, zoom);
            assert!(close(camera.to_scene(pointer), under), "{zoom}");
        }
    }

    #[test]
    fn zoom_stays_between_ten_and_three_thousand_percent() {
        let mut camera = Camera::default();
        camera.zoom_to(1000., [0., 0.]);
        assert_eq!(camera.zoom, 30.);
        camera.zoom_to(0., [0., 0.]);
        assert_eq!(camera.zoom, 0.1);
    }

    #[test]
    fn fit_centres_the_area_and_never_enlarges_it() {
        let area = Rect {
            x: 100.,
            y: 100.,
            width: 2000.,
            height: 500.,
        };
        let camera = Camera::fit(area, [1000., 800.], [0., 0.]);
        assert_eq!(camera.zoom, 0.5);
        assert!(close(camera.to_scene([500., 400.]), [1100., 350.]));

        let small = Camera::fit(
            Rect {
                width: 10.,
                height: 10.,
                ..area
            },
            [1000., 800.],
            [0., 0.],
        );
        assert_eq!(small.zoom, 1.);
        assert!(close(small.to_scene([500., 400.]), [105., 105.]));

        // Nada fica atrás das barras.
        let tall = Rect {
            height: 2000.,
            ..area
        };
        let shown = Camera::fit(tall, [1000., 800.], [66., 60.]).to_screen(tall);
        assert!(close([shown.y, shown.y + shown.height], [66., 740.]));
    }
}
