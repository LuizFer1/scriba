//! O que se faz fora da thread da interface: cortar o que passa do teto e pintar
//! os desenhos.

use std::sync::Arc;

use gpui_kit::{DevicePixels, ParsedSvg, RenderImage, SvgRenderer, SvgSize, size};
use scriba_community::content::fit;
use scriba_community::svg::{Refused, rewrite};
use scriba_plugin_api::{Content, Part};

/// Os pixels que os desenhos de um conteúdo somam. Acima disso eles são
/// pintados menores e esticados.
const MAX_PIXELS: f32 = 8_000_000.;

#[derive(Clone)]
pub(crate) struct Painter {
    pub renderer: SvgRenderer,
    /// Os pixels de tela por pixel do desenho.
    pub scale: f32,
}

/// Um desenho pintado, com o tamanho sem zoom.
#[derive(Clone)]
pub(crate) struct Picture {
    svg: Arc<ParsedSvg>,
    pub width: f32,
    pub height: f32,
    pub label: String,
    pub image: Arc<RenderImage>,
}

pub(crate) enum Painted {
    Plain(Part),
    Picture(Picture),
    Refused(Refused),
}

/// Um conteúdo pronto para aparecer.
pub(crate) struct Ready {
    pub parts: Vec<Painted>,
    /// Passou do teto, e o resto ficou de fora.
    pub cut: bool,
}

impl Painter {
    pub fn paint(&self, content: Content) -> Ready {
        let (content, cut) = fit(content);
        let mut left = MAX_PIXELS;
        let paint = |part| match part {
            Part::Svg { svg, label } => match self.picture(&svg, label, &mut left) {
                Ok(picture) => Painted::Picture(picture),
                Err(why) => Painted::Refused(why),
            },
            part => Painted::Plain(part),
        };
        Ready {
            parts: content.parts.into_iter().map(paint).collect(),
            cut,
        }
    }

    fn picture(&self, svg: &str, label: String, left: &mut f32) -> Result<Picture, Refused> {
        let drawing = rewrite(svg)?;
        let failed = |error: String| Refused::NotSvg(error);
        let svg = self.renderer.parse_svg(drawing.svg.as_bytes());
        let svg = svg.map_err(|error| failed(error.to_string()))?;
        let (width, height) = (drawing.width, drawing.height);
        let image = self.raster(&svg, (width, height), left)?;
        Ok(Picture {
            svg: Arc::new(svg),
            width,
            height,
            label,
            image,
        })
    }

    fn raster(
        &self,
        svg: &ParsedSvg,
        (width, height): (f32, f32),
        left: &mut f32,
    ) -> Result<Arc<RenderImage>, Refused> {
        let area = (width * height).max(1.);
        let scale = self.scale.min((*left / area).max(0.).sqrt());
        let device = |side: f32| DevicePixels(((side * scale).ceil() as i32).max(1));
        *left -= area * scale * scale;
        let exact = SvgSize::ExactSize(size(device(width), device(height)));
        self.renderer
            .render_parsed(svg, exact)
            .map_err(|error| Refused::NotSvg(error.to_string()))
    }

    /// As imagens dos mesmos desenhos nesta escala; nada no lugar da que falhou.
    pub fn repaint(&self, pictures: &[Picture]) -> Vec<Option<Arc<RenderImage>>> {
        let mut left = MAX_PIXELS;
        let size = |picture: &Picture| (picture.width, picture.height);
        pictures
            .iter()
            .map(|picture| self.raster(&picture.svg, size(picture), &mut left).ok())
            .collect()
    }
}
