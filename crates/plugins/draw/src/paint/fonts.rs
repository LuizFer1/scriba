//! As fontes: Excalifont e Virgil (OFL-1.1, em `assets/fonts`) vão no
//! executável; as outras famílias caem na do sistema mais parecida.

use std::sync::{Arc, LazyLock};

use resvg::usvg::fontdb::Database;

const EXCALIFONT: &[u8] = include_bytes!("../../assets/fonts/Excalifont.ttf");
const VIRGIL: &[u8] = include_bytes!("../../assets/fonts/Virgil.ttf");

/// Lidas na primeira chamada de `raster`, de `outline_svg` ou de um `svg` com
/// imagem SVG, mesmo sem texto. Demora: fora da thread da interface.
static FONTS: LazyLock<Arc<Database>> = LazyLock::new(|| {
    let mut fonts = Database::new();
    fonts.load_font_data(EXCALIFONT.to_vec());
    fonts.load_font_data(VIRGIL.to_vec());
    fonts.load_system_fonts();
    Arc::new(fonts)
});

/// As do executável, para o campo de texto do quadro usar as mesmas.
pub(crate) fn bundled() -> [&'static [u8]; 2] {
    [EXCALIFONT, VIRGIL]
}

pub(super) fn database() -> Arc<Database> {
    FONTS.clone()
}

/// Uma família do Excalidraw: a lista de fontes e as medidas em relação ao
/// tamanho (`font-metadata.ts`). Toda lista termina numa fonte do executável:
/// sem nenhuma, o texto sumiria.
pub(super) struct Family {
    pub css: &'static str,
    pub line_height: f64,
    pub ascender: f64,
    pub descender: f64,
}

pub(super) const EXCALIDRAW: i64 = 5;
/// A letra comum, para o que o Scriba escreve por conta própria.
pub(super) const PLAIN: &str =
    "'Segoe UI', Helvetica, Arial, 'Liberation Sans', sans-serif, Excalifont";

/// A altura da linha da família, em tamanhos de letra.
pub(crate) fn line_height(id: i64) -> f64 {
    family(id).line_height
}

pub(super) fn family(id: i64) -> Family {
    let (css, line_height, units, ascender, descender) = match id {
        1 => ("Virgil", 1.25, 1000., 886., -374.),
        2 => (
            "Helvetica, Arial, 'Liberation Sans', sans-serif, Excalifont",
            1.15,
            2048.,
            1577.,
            -471.,
        ),
        3 => (
            "'Cascadia Code', Consolas, 'DejaVu Sans Mono', monospace, Excalifont",
            1.2,
            2048.,
            1900.,
            -480.,
        ),
        6 => ("Nunito, sans-serif, Excalifont", 1.25, 1000., 1011., -353.),
        7 => (
            "'Lilita One', sans-serif, Excalifont",
            1.15,
            1000.,
            923.,
            -220.,
        ),
        8 => (
            "'Comic Shanns', 'Comic Sans MS', cursive, Excalifont",
            1.25,
            1000.,
            750.,
            -250.,
        ),
        9 => (
            "'Liberation Sans', Arial, sans-serif, Excalifont",
            1.15,
            2048.,
            1854.,
            -434.,
        ),
        10 => (
            "Assistant, sans-serif, Excalifont",
            1.25,
            2048.,
            1021.,
            -287.,
        ),
        _ => ("Excalifont", 1.25, 1000., 886., -374.),
    };
    Family {
        css,
        line_height,
        ascender: ascender / units,
        descender: descender / units,
    }
}
