//! O que um SVG de fora pode pedir ao ser lido. Sozinho, o `usvg` abre o
//! arquivo que uma imagem de dentro citar, e no Windows um endereço de rede
//! entrega a senha da conta, cifrada, a quem o escreveu. E poucos bytes pedem
//! gigabytes de imagem.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock};

use gpui_kit::{
    App, Asset, ImageAssetLoader, ImageCacheError, ImageSource, RenderImage, Resource,
    SMOOTH_SVG_SCALE_FACTOR,
};
use resvg::usvg::fontdb::{Database, Family, Query};
use resvg::usvg::{
    FontResolver, Group, ImageHrefResolver, ImageKind, Node, Options, Paint, Pattern, Size,
    Transform, Tree, WriteOptions,
};

/// Os pixels de uma imagem que ainda se abre.
pub const MAX_PIXELS: usize = 64_000_000;
/// Um SVG maior que isto não é lido.
const MAX_BYTES: usize = 50 * 1024 * 1024;
/// O que as imagens de dentro somam: um `<use>` repete a mesma quantas vezes
/// quiser.
const MAX_INNER_BYTES: usize = 256 * 1024 * 1024;
/// O mesmo num SVG montado pelo Scriba.
pub const MAX_OWN_BYTES: usize = 512 * 1024 * 1024;
/// Os níveis de um SVG dentro do outro.
const MAX_NESTED: usize = 3;
/// Os nós vistos à procura de padrões: máscaras que se citam os multiplicam.
const MAX_NODES: usize = 2_000_000;
/// Os grupos um dentro do outro: quem pinta gasta pilha em cada um.
const MAX_LEVELS: usize = 100;
/// A pilha de quem lê um SVG de fora, que o `usvg` deixa ir a mil níveis. As
/// threads de fundo do sistema têm 1 MB.
const STACK: usize = 64 * 1024 * 1024;
/// O lado, em pixels, de que o GPUI não passa ao pintar um SVG.
const MAX_PAINTED: f64 = 8192.;

/// As fontes do sistema, lidas na primeira imagem SVG de uma nota. Demora: fora
/// da thread da interface.
static FONTS: LazyLock<Arc<Database>> = LazyLock::new(|| {
    let mut fonts = Database::new();
    fonts.load_system_fonts();
    Arc::new(fonts)
});

/// O que a leitura de um SVG pediu.
struct Asked {
    /// O que as imagens de dentro ainda podem somar.
    bytes: AtomicUsize,
    nested: AtomicUsize,
    /// Se alguma imagem de dentro ficou de fora.
    refused: AtomicBool,
}

impl Asked {
    fn new(bytes: usize) -> Arc<Self> {
        Arc::new(Self {
            bytes: bytes.into(),
            nested: AtomicUsize::default(),
            refused: AtomicBool::default(),
        })
    }

    fn allows(&self, data: &[u8]) -> bool {
        let take = |left: usize| left.checked_sub(data.len());
        let fits = self
            .bytes
            .try_update(Ordering::Relaxed, Ordering::Relaxed, take);
        let safe = match imagesize::blob_size(data) {
            Ok(size) => size.width.saturating_mul(size.height) <= MAX_PIXELS,
            // Sem tamanho conhecido, só o que vai ser lido como SVG.
            Err(_) => imagesize::image_type(data).is_err() && readable(data),
        };
        safe && fits.is_ok()
    }

    fn image(&self, decode: impl FnOnce() -> Option<ImageKind>, data: &[u8]) -> Option<ImageKind> {
        let level = self.nested.fetch_add(1, Ordering::Relaxed);
        let allowed = level < MAX_NESTED && self.allows(data);
        self.refused.fetch_or(!allowed, Ordering::Relaxed);
        let image = allowed.then(decode).flatten();
        self.nested.fetch_sub(1, Ordering::Relaxed);
        image
    }
}

/// Se dá para passar os bytes ao `usvg`: um `.svgz` ele descompacta sem teto, e
/// cada `&nome;` repete a entidade inteira, até 255 vezes por nível.
fn readable(data: &[u8]) -> bool {
    if data.len() > MAX_BYTES || data.starts_with(&[0x1f, 0x8b]) {
        return false;
    }
    let text = std::str::from_utf8(data).unwrap_or_default();
    let (Some(first), Some(last)) = (text.find("<!ENTITY"), text.rfind("<!ENTITY")) else {
        return true;
    };
    // Até o fim do valor da última: nenhuma é maior que todas juntas.
    let value = text.get(last..).map_or(0, |last| {
        let mut quoted = last.split(['"', '\'']);
        quoted.next();
        quoted.next().map_or(last.len(), str::len)
    });
    let declared = last - first + value;
    let uses = text.matches('&').count();
    declared.saturating_mul(255).saturating_mul(uses) <= MAX_INNER_BYTES
}

fn options(asked: &Arc<Asked>, fonts: Arc<Database>) -> Options<'static> {
    let decode = ImageHrefResolver::default_data_resolver();
    let select = FontResolver::default_font_selector();
    let (inner, outside) = (asked.clone(), asked.clone());
    Options {
        fontdb: fonts,
        font_resolver: FontResolver {
            // Sem a fonte pedida, a comum ou qualquer uma: o texto não some.
            select_font: Box::new(move |font, fonts| {
                let common = Query {
                    families: &[Family::SansSerif],
                    ..Query::default()
                };
                select(font, fonts)
                    .or_else(|| fonts.query(&common))
                    .or_else(|| Some(fonts.faces().next()?.id))
            }),
            ..FontResolver::default()
        },
        image_href_resolver: ImageHrefResolver {
            resolve_data: Box::new(move |mime, data, options| {
                inner.image(|| decode(mime, data.clone(), options), &data)
            }),
            resolve_string: Box::new(move |_, _| {
                outside.refused.store(true, Ordering::Relaxed);
                None
            }),
        },
        ..Options::default()
    }
}

fn open(data: &[u8], fonts: Arc<Database>, asked: &Arc<Asked>) -> Option<Tree> {
    Tree::from_data(data, &options(asked, fonts)).ok()
}

/// Faz `work` numa thread com pilha de sobra.
fn roomy<T: Send>(work: impl FnOnce() -> T + Send) -> Option<T> {
    std::thread::scope(|scope| {
        let thread = std::thread::Builder::new().stack_size(STACK);
        thread.spawn_scoped(scope, work).ok()?.join().ok()
    })
}

/// Lê um SVG sem ir ao disco nem à rede: das imagens de dentro, só as que vêm
/// nele mesmo, em `data:`. O lido se pinta em qualquer thread.
pub fn read(data: &[u8], fonts: Arc<Database>) -> Option<Tree> {
    let open = || {
        let tree = open(data, fonts, &Asked::new(MAX_INNER_BYTES))?;
        largest_pattern(&tree).is_finite().then_some(tree)
    };
    readable(data).then(|| roomy(open)).flatten().flatten()
}

/// Como [`read`], um SVG montado pelo Scriba com imagens que ele já leu: pode ser
/// maior.
pub fn read_own(svg: &str, fonts: Arc<Database>) -> Option<Tree> {
    open(svg.as_bytes(), fonts, &Asked::new(MAX_OWN_BYTES))
}

/// A maior imagem, em pixels, que um padrão do desenho pede sem zoom: o `resvg`
/// a cria inteira, mesmo que só um canto dela apareça. Infinita, se o desenho é
/// complicado demais.
pub fn largest_pattern(tree: &Tree) -> f64 {
    let mut left = Left {
        nodes: MAX_NODES,
        levels: MAX_LEVELS,
    };
    largest(tree.root(), 1., &mut left)
}

/// Quanto do desenho ainda se percorre.
struct Left {
    nodes: usize,
    levels: usize,
}

/// Quanto `transform` estica uma reta, na direção em que mais estica.
fn stretch(transform: Transform) -> f64 {
    let sides = [transform.sx, transform.ky, transform.kx, transform.sy];
    let [a, b, c, d] = sides.map(f64::from);
    let (squares, area) = (a * a + b * b + c * c + d * d, 2. * (a * d - b * c));
    let spread = (squares * squares - area * area).max(0.).sqrt();
    ((squares + spread) / 2.).sqrt()
}

fn pattern_size(pattern: &Pattern, zoom: f64, left: &mut Left) -> f64 {
    let zoom = zoom * stretch(pattern.transform());
    let rect = pattern.rect();
    let size = f64::from(rect.width()) * f64::from(rect.height()) * zoom * zoom;
    size.max(largest(pattern.root(), zoom, left))
}

/// O de [`largest_pattern`] num grupo pintado com `zoom`. Os esticões de cada
/// nível se multiplicam, mesmo que um desfaça o outro: num grupo com filtro o
/// `resvg` deixa o giro para depois, e já não desfazem.
fn largest(group: &Group, zoom: f64, left: &mut Left) -> f64 {
    let Some(levels) = left.levels.checked_sub(1) else {
        return f64::INFINITY;
    };
    left.levels = levels;
    let zoom = zoom * stretch(group.transform());
    let mut most: f64 = 0.;
    for node in group.children() {
        let Some(nodes) = left.nodes.checked_sub(1) else {
            return f64::INFINITY;
        };
        left.nodes = nodes;
        let found = match node {
            Node::Group(group) => {
                let mut inside = largest(group, zoom, left);
                // O recorte, a máscara e o filtro contam a partir do grupo.
                let here = zoom * stretch(group.transform());
                node.subroots(|root| inside = inside.max(largest(root, here, left)));
                inside
            }
            Node::Path(path) => {
                let paints = [
                    path.fill().map(|fill| fill.paint()),
                    path.stroke().map(|stroke| stroke.paint()),
                ];
                let sizes = paints.into_iter().flatten().map(|paint| match paint {
                    Paint::Pattern(pattern) => pattern_size(pattern, zoom, left),
                    _ => 0.,
                });
                sizes.fold(0., f64::max)
            }
            Node::Image(image) => match image.kind() {
                ImageKind::SVG(tree) => largest(tree.root(), zoom, left),
                _ => 0.,
            },
            Node::Text(text) => largest(text.flattened(), zoom, left),
        };
        most = most.max(found);
    }
    left.levels += 1;
    most
}

/// Quantos pixels por unidade o GPUI usa num SVG deste tamanho (`rasterize_tree`).
fn painted_scale(size: Size) -> f64 {
    let longest = f64::from(size.width().max(size.height()));
    f64::from(SMOOTH_SVG_SCALE_FACTOR).min(MAX_PAINTED / longest)
}

/// O texto de um desenho lido. O `usvg` só escapa as aspas dos nomes: um `&` ou
/// um `<` deixaria o SVG inválido, ou o nome de um seria lido como o de outro.
pub fn write(tree: &Tree, options: &WriteOptions) -> String {
    let mut quoted = false;
    let letters = tree.to_string(options);
    let safe = letters.chars().map(|letter| match letter {
        '&' | '<' if quoted => '_',
        '"' => {
            quoted = !quoted;
            letter
        }
        _ => letter,
    });
    safe.collect()
}

/// O SVG como o GPUI pode lê-lo, que não tem essas regras: escrito de novo a
/// partir do que foi lido aqui, com os textos em contorno e nada de fora. Nada,
/// se ele pede mais do que se abre.
///
/// Os bytes do arquivo nunca vão ao GPUI: o que uma leitura deixa de ver, como
/// a máscara de um texto sem fonte, a outra abriria.
fn defused(data: &[u8]) -> Option<String> {
    let text = write(&read(data, FONTS.clone())?, &WriteOptions::default());
    // O que se mede é o escrito, como o GPUI o lerá: ele pode diferir do lido.
    let asked = Asked::new(MAX_INNER_BYTES);
    let tree = roomy(|| open(text.as_bytes(), Arc::default(), &asked))??;
    let pixels = largest_pattern(&tree) * painted_scale(tree.size()).powi(2);
    let fits = pixels <= MAX_PIXELS as f64 && !asked.refused.load(Ordering::Relaxed);
    fits.then_some(text)
}

/// O que há num arquivo de imagem, pelo começo dele: o GPUI lê como SVG tudo o
/// que não reconhece, seja qual for a extensão.
enum Picture {
    Raster,
    Svg(Vec<u8>),
}

fn picture(path: &Path) -> std::io::Result<Option<Picture>> {
    let mut start = Vec::new();
    File::open(path)?.take(64).read_to_end(&mut start)?;
    if image::guess_format(&start).is_ok() {
        return Ok(Some(Picture::Raster));
    }
    if std::fs::metadata(path)?.len() > MAX_BYTES as u64 {
        return Ok(None);
    }
    Ok(Some(Picture::Svg(std::fs::read(path)?)))
}

/// A imagem de um arquivo, com o SVG lido com cuidado.
enum Loader {}

impl Asset for Loader {
    type Source = PathBuf;
    type Output = Result<Arc<RenderImage>, ImageCacheError>;

    fn load(path: PathBuf, cx: &mut App) -> impl Future<Output = Self::Output> + Send + 'static {
        let renderer = cx.svg_renderer();
        let raster = ImageAssetLoader::load(Resource::from(path.clone()), cx);
        async move {
            let refused = || ImageCacheError::Asset("SVG recusado".into());
            match picture(&path)? {
                Some(Picture::Raster) => raster.await,
                Some(Picture::Svg(data)) => {
                    let paint = || {
                        renderer
                            .render_single_frame(defused(&data)?.as_bytes(), 1.)
                            .ok()
                    };
                    roomy(paint).flatten().ok_or_else(refused)
                }
                None => Err(refused()),
            }
        }
    }
}

/// A imagem de `path` para uma nota.
pub(crate) fn image_source(path: PathBuf) -> ImageSource {
    ImageSource::from(move |window: &mut gpui_kit::Window, cx: &mut App| {
        window.use_asset::<Loader>(&path, cx)
    })
}

/// Esquece a imagem de `path`, que pode ter mudado.
pub(crate) fn forget(path: &PathBuf, cx: &mut App) {
    cx.remove_asset::<Loader>(path);
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use std::sync::Arc;

    use super::{MAX_PIXELS, defused, largest_pattern, read, readable};
    use resvg::usvg::{Options, Tree};

    fn svg(inside: &str) -> String {
        format!("<svg xmlns='http://www.w3.org/2000/svg' width='10' height='10'>{inside}</svg>")
    }

    fn safe(inside: &str) -> Option<String> {
        defused(svg(inside).as_bytes())
    }

    #[test]
    fn the_address_of_an_inner_image_goes_and_the_drawing_stays() {
        let rect = "<rect width='9' height='9' fill='red'/>";
        for address in [r"\\mal.example\s\a.png", "C:/fotos/a.png", "file:///a.png"] {
            for quote in ["'", "\""] {
                let image = format!("<image href={quote}{address}{quote} width='5' height='5'/>");
                let out = safe(&format!("{image}{rect}")).unwrap();
                assert!(!out.contains(address), "{out}");
                assert!(out.contains("#ff0000"), "{out}");
            }
        }
        // Nem escrito de outro jeito, nem onde só quem acha a letra do texto o
        // lê: na máscara e no filtro dele.
        let hidden = "<image href='&#92;&#92;mal.example/a.png' width='5' height='5'/>";
        let masked = format!("<mask id='m'>{hidden}</mask><g mask='url(#m)'><text>oi</text></g>");
        let filtered = "<filter id='f'><feImage href='//mal.example/a.png'/></filter>\
                        <text filter='url(#f)'>oi</text>";
        for inside in [hidden, &masked, filtered] {
            let out = safe(&format!("{inside}{rect}")).unwrap();
            assert!(!out.contains("mal.example"), "{out}");
            assert!(out.contains("#ff0000"), "{out}");
        }
    }

    #[test]
    fn a_text_goes_as_outlines() {
        // Sem fonte nenhuma, como o GPUI lê o que recebe.
        let out = safe("<text y='9' font-family='nenhuma'>oi</text>").unwrap();
        assert!(!out.contains("<text"), "{out}");
        let tree = Tree::from_str(&out, &Options::default()).unwrap();
        assert!(tree.root().has_children(), "{out}");
    }

    #[test]
    fn a_pattern_that_asks_for_gigabytes_is_not_painted() {
        let pattern = |side: u32, inside: &str| {
            format!(
                "<pattern id='p' patternUnits='userSpaceOnUse' width='{side}' height='{side}'>\
                 <rect width='4' height='4'/></pattern>{inside}"
            )
        };
        let filled = "<rect width='9' height='9' fill='url(#p)'/>";
        assert!(safe(&pattern(100, filled)).is_some());
        assert_eq!(safe(&pattern(2_000_000, filled)), None);
        // Num texto também, e um SVG grande é pintado com menos zoom.
        let text = "<text y='9' fill='url(#p)'>oi</text>";
        assert_eq!(safe(&pattern(2_000_000, text)), None);
        let large = |side: u32| {
            let inside = pattern(4500, filled);
            let svg = svg(&inside).replace(
                "width='10' height='10'",
                &format!("width='{side}' height='{side}'"),
            );
            defused(svg.as_bytes())
        };
        assert!(large(10).is_none() && large(5000).is_some());
        // O zoom de um grupo e o de uma máscara também contam.
        let zoomed = format!("<g transform='scale(1000)'>{filled}</g>");
        assert_eq!(safe(&pattern(100, &zoomed)), None);
        let masked = format!(
            "<mask id='m' maskUnits='userSpaceOnUse' width='9' height='9'>{filled}</mask>\
             <g transform='scale(1000)' mask='url(#m)'><rect width='9' height='9'/></g>"
        );
        assert_eq!(safe(&pattern(100, &masked)), None);
        // Num grupo com filtro, o giro de fora não desfaz o de dentro.
        let turned = "<filter id='f' filterUnits='userSpaceOnUse' width='10' height='10'>\
                      <feOffset/></filter><g transform='rotate(45)' filter='url(#f)'>\
                      <g transform='rotate(-45) scale(1000 .001)'>\
                      <rect width='9' height='9000' fill='url(#p)'/></g></g>";
        assert_eq!(safe(&pattern(100, turned)), None);
        // Girar e voltar não muda o tamanho.
        let back = format!("<g transform='rotate(30)'><g transform='rotate(-30)'>{filled}</g></g>");
        assert!(safe(&pattern(3900, &back)).is_some());

        let tree = read(svg(&pattern(100, filled)).as_bytes(), Arc::default()).unwrap();
        assert_eq!(largest_pattern(&tree), 10_000.);
    }

    #[test]
    fn a_name_is_not_read_as_another() {
        // Um nome escrito sem escapar seria lido como outro: o do padrão grande
        // viraria o do pequeno.
        let pattern = |id: &str, side: &str| {
            format!(
                "<pattern id='{id}' patternUnits='userSpaceOnUse' width='{side}' \
                 height='{side}'><rect width='4' height='4'/></pattern>"
            )
        };
        let twice = format!(
            "{}{}<rect width='9' height='9' fill='url(#p)'/><g transform='scale(.0001)'>\
             <rect width='9e4' height='9e4' fill='url(#&amp;#112;)'/></g>",
            pattern("p", "5"),
            pattern("&amp;#112;", "1e6"),
        );
        let out = safe(&twice).unwrap();
        let tree = Tree::from_str(&out, &Options::default()).unwrap();
        assert!(largest_pattern(&tree) <= 1e4 + 1., "{out}");
    }

    #[test]
    fn a_name_is_not_read_as_a_file() {
        // O nome do desenho citado num filtro, com um espaço, vira um caminho.
        let named = |id: &str| {
            format!(
                "<filter id='f'><feImage href='#ok'/></filter><g id='ok'><g id='{id}'>\
                 <rect width='5' height='5'/></g></g><rect width='9' height='9' filter='url(#f)'/>"
            )
        };
        assert!(safe(&named("b")).is_some());
        assert_eq!(
            safe(&named("a b/../../Windows/Web/Screen/img100.jpg")),
            None
        );
    }

    #[test]
    fn a_name_with_markup_does_not_lose_the_drawing() {
        let gradient = "<linearGradient id='Q&amp;A&lt;1'><stop stop-color='red'/>\
                        <stop offset='1' stop-color='blue'/></linearGradient>\
                        <rect width='9' height='9' fill='url(#Q&amp;A&lt;1)'/>";
        let named = "<g id='Q&amp;A'><rect width='9' height='9' fill='red'/></g>";
        for inside in [gradient, named] {
            let out = safe(inside).unwrap();
            let tree = Tree::from_str(&out, &Options::default());
            assert!(tree.unwrap().root().has_children(), "{out}");
            assert!(out.contains("#ff0000"), "{out}");
        }
    }

    #[test]
    fn an_image_too_large_or_repeated_too_often_is_refused() {
        // Só o cabeçalho de um PNG de 100 000 × 100 000.
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR".to_vec();
        png.extend(100_000u32.to_be_bytes());
        png.extend(100_000u32.to_be_bytes());
        png.extend([8, 6, 0, 0, 0, 0, 0, 0, 0]);
        assert!(100_000usize.pow(2) > MAX_PIXELS);
        let hex: String = png.iter().map(|byte| format!("%{byte:02x}")).collect();
        let huge = format!("<image href='data:image/png,{hex}' width='5' height='5'/>");
        assert!(!safe(&huge).unwrap().contains("<image"));

        let name = "a".repeat(200_000);
        let swollen = |uses: usize| {
            format!(
                "<!DOCTYPE svg [<!ENTITY e \"{name}\">]>{}",
                svg(&format!("<text>{}</text>", "&e;".repeat(uses)))
            )
        };
        assert!(readable(swollen(1).as_bytes()));
        assert_eq!(defused(swollen(100_000).as_bytes()), None);
        assert_eq!(defused(&[0x1f, 0x8b, 0, 0]), None);
    }

    #[test]
    fn deep_groups_and_svgs_do_not_use_up_the_stack() {
        let deep = |levels: usize| {
            let (open, close) = ("<g opacity='.9'>".repeat(levels), "</g>".repeat(levels));
            svg(&format!("{open}<rect width='9' height='9'/>{close}"))
        };
        // As threads em que se pinta têm 1 MB de pilha.
        let paint = std::thread::Builder::new()
            .stack_size(1024 * 1024)
            .spawn(move || {
                let opens = |text: String| {
                    let Some(tree) = read(text.as_bytes(), Arc::default()) else {
                        return false;
                    };
                    let mut pixels = resvg::tiny_skia::Pixmap::new(9, 9).unwrap();
                    resvg::render(&tree, Default::default(), &mut pixels.as_mut());
                    true
                };
                let within = |mut text: String, times: usize| {
                    for _ in 0..times {
                        let hex: String = text.bytes().map(|byte| format!("%{byte:02x}")).collect();
                        let href = format!("data:image/svg+xml,{hex}");
                        text = svg(&format!("<image href='{href}' width='5' height='5'/>"));
                    }
                    text
                };
                assert!(opens(deep(90)));
                assert!(!opens(deep(900)));
                assert!(!opens(within(deep(900), 2)));
                assert!(opens(within(deep(90), 4)));
            });
        paint.unwrap().join().unwrap();
    }
}
