//! As cores de um diagrama e o documento de tema que o `merman` recebe.

use serde_json::{Value, json};

pub type Rgb = [u8; 3];

/// As cores com que um diagrama é desenhado, e a fonte do texto dele.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Palette {
    pub dark: bool,
    /// A família da fonte do editor.
    pub font: String,
    pub canvas: Rgb,
    pub node: Rgb,
    pub callout: Rgb,
    pub guide: Rgb,
    pub connector: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
    pub accent: Rgb,
    pub info: Rgb,
    pub success: Rgb,
    pub warning: Rgb,
    pub danger: Rgb,
}

fn hex([r, g, b]: Rgb) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// `a·t + b·(1−t)` por canal.
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    let channel = |a: u8, b: u8| (f32::from(a) * t + f32::from(b) * (1. - t)).round() as u8;
    [
        channel(a[0], b[0]),
        channel(a[1], b[1]),
        channel(a[2], b[2]),
    ]
}

impl Palette {
    /// O documento de tema v2 do `merman`, que estende `studio`.
    pub(crate) fn theme(&self) -> Value {
        let appearance = if self.dark { "dark" } else { "light" };
        let (node, text) = (hex(self.node), hex(self.text));
        let callout = hex(self.callout);
        json!({
            "schema_version": 2,
            "extends": "studio",
            // Sem sombra: ela tira quase todos os tipos do perfil compacto.
            "form": {
                "elevation": "flat", "radius": 6, "container_radius": 8,
                "stroke_width": 1, "connector_width": 1.25,
                "chart": {"pie_opacity": 1}
            },
            "typography": {
                "sans": [self.font, "Segoe UI", "Noto Sans", "sans-serif"],
                "base_size_px": 14, "label_weight": 400, "title_weight": 600
            },
            "appearances": {appearance: {
                "seed": {
                    "canvas": hex(self.canvas), "ink": text, "accent": hex(self.accent),
                    "surface": node, "callout": callout
                },
                "roles": {
                    "surface.node": node,
                    "surface.container": hex(mix(self.node, self.canvas, 0.5)),
                    "surface.callout": callout,
                    "surface.emphasis": node,
                    "stroke.border": hex(mix(self.connector, self.canvas, 0.57)),
                    "stroke.connector": hex(self.connector),
                    "stroke.guide": hex(self.guide),
                    "text.primary": text,
                    "text.muted": hex(self.muted),
                    "text.title": text,
                    "text.callout": text,
                    "text.on_emphasis": text,
                    "status.info": hex(self.info),
                    "status.success": hex(self.success),
                    "status.warn": hex(self.warning),
                    "status.danger": hex(self.danger)
                },
                "data": self.data()
            }}
        })
    }

    /// As dez cores das séries (pizza, gráficos, mapa mental).
    fn data(&self) -> Value {
        // Violeta, rosa, ciano, lima e magenta não vêm do tema do app.
        let ([violet, pink, cyan, lime, magenta], strength) = if self.dark {
            let fixed = [
                [0xa7, 0x8b, 0xfa],
                [0xfb, 0x71, 0x85],
                [0x38, 0xbd, 0xf8],
                [0xa3, 0xe6, 0x35],
                [0xe8, 0x79, 0xf9],
            ];
            (fixed, 0.38)
        } else {
            let fixed = [
                [0x7c, 0x3a, 0xed],
                [0xbe, 0x12, 0x3c],
                [0x03, 0x69, 0xa1],
                [0x4d, 0x7c, 0x0f],
                [0xa2, 0x1c, 0xaf],
            ];
            (fixed, 0.30)
        };
        let inks = [
            self.connector,
            self.accent,
            self.info,
            self.success,
            violet,
            self.warning,
            pink,
            cyan,
            lime,
            magenta,
        ];
        json!({
            "ink": inks.map(hex),
            "fill": inks.map(|ink| hex(mix(ink, self.canvas, strength))),
            "fill_ink": hex(self.text)
        })
    }
}
