//! Os blocos ```` ```mermaid ```` de uma janela: o cache dos desenhos, os
//! pedidos em segundo plano e o que cada aba está editando.

use std::cell::Cell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use scriba_core::blocks::BlockResult;
use scriba_core::vault::VaultPath;
use scriba_shell::app;
use scriba_shell::editor::{CodeBlock, MarkdownEditor};
use scriba_shell::plugins::Registrar;
use scriba_shell::theme;
use scriba_shell::workspace::blocks::{
    BlockContext, BlockExporter, BlockHost, register_blocks, set_live_renderer,
};

use crate::diagram::{Font, Measure, draw, natural_size};
use crate::error::Failure;
use crate::palette::Palette;
use crate::view;

/// Desenhos guardados por janela.
const CACHED: usize = 64;
/// Os bytes que as imagens deles podem ocupar: cada pausa na digitação de um
/// diagrama grande deixa uma.
const CACHED_BYTES: usize = 128 * 1024 * 1024;
/// A pausa na digitação antes de desenhar o bloco em edição.
const TYPING_PAUSE: Duration = Duration::from_millis(300);
/// Um desenho mais demorado que isto avisa que está a caminho.
const SLOW: Duration = Duration::from_millis(200);

/// O corpo do bloco e as cores com que é desenhado.
type Key = (String, Palette);

struct Picture {
    svg: Arc<ParsedSvg>,
    /// A largura e a altura sem zoom.
    natural: (f32, f32),
    image: Arc<RenderImage>,
    /// Os pixels de tela por pixel natural pedidos por último.
    scale: f32,
    /// A imagem na nova resolução; até chegar, a atual aparece esticada.
    redraw: Option<Task<()>>,
}

enum State {
    Drawing {
        /// Espera a pausa de quem digita.
        delayed: bool,
        slow: bool,
        _task: Task<()>,
    },
    Ready(Box<Picture>),
    Failed(Failure),
}

struct Entry {
    state: State,
    /// O último quadro em que um bloco o pediu.
    seen: u64,
}

/// O bloco que uma aba está editando.
struct Editing {
    unit: usize,
    key: Key,
    /// O último corpo dele que deu um desenho.
    good: Option<Key>,
    /// O erro do último corpo terminado, mantido enquanto o próximo é desenhado.
    failure: Option<Failure>,
}

/// O desenho de um bloco, com o tamanho já no zoom.
pub(crate) struct Visual {
    pub image: Arc<RenderImage>,
    pub width: f32,
    pub height: f32,
}

/// O que um bloco mostra agora.
#[derive(Default)]
pub(crate) struct Shown {
    pub picture: Option<Visual>,
    pub failure: Option<Failure>,
    /// Ainda desenhando depois de [`SLOW`].
    pub slow: bool,
}

/// Uma por janela; o desenho de cada bloco `mermaid` de cada editor sai daqui.
#[derive(Default)]
pub struct Diagrams {
    cache: HashMap<Key, Entry>,
    editing: HashMap<u64, Editing>,
    /// Conta os quadros em que algum bloco foi desenhado.
    frame: u64,
    ticking: bool,
    /// [`CACHED_BYTES`]; os testes o diminuem.
    budget: usize,
    /// Ligado pelos testes: os desenhos pedidos não terminam.
    held: bool,
}

pub fn register(cx: &mut Registrar) {
    register_blocks(cx, |_: &BlockContext, cx| {
        Box::new(Host(cx.new(|cx| {
            cx.on_release(Diagrams::release).detach();
            Diagrams {
                budget: CACHED_BYTES,
                ..Diagrams::default()
            }
        })))
    });
}

/// Do corpo do bloco à imagem, fora da thread da interface.
fn paint(
    renderer: &SvgRenderer,
    body: &str,
    palette: &Palette,
    scale: f32,
) -> Result<Picture, Failure> {
    let svg = drawn(renderer, body, palette)?;
    let natural =
        natural_size(&svg).ok_or_else(|| Failure::Other("SVG without a viewBox".into()))?;
    let svg = renderer
        .parse_svg(svg.as_bytes())
        .map_err(|error| Failure::Other(error.to_string()))?;
    let image = raster(renderer, &svg, natural, scale)?;
    Ok(Picture {
        svg: Arc::new(svg),
        natural,
        image,
        scale,
        redraw: None,
    })
}

/// O SVG do corpo, medido por quem vai desenhá-lo.
fn drawn(renderer: &SvgRenderer, body: &str, palette: &Palette) -> Result<String, Failure> {
    let measure = measure(renderer.clone());
    // A primeira medida carrega as fontes: feita antes, não conta no prazo do
    // desenho.
    let font = Font {
        family: palette.font.clone(),
        size: 14.,
        weight: "400".into(),
        style: "normal".into(),
    };
    measure("Ação", &font);
    draw(body, palette, &measure)
}

/// O SVG com os `id` próprios da ocorrência `nth`: o mesmo bloco pode sair duas
/// vezes na página.
fn numbered(svg: String, nth: usize) -> String {
    let id = svg
        .split_once("id=\"")
        .and_then(|(_, rest)| rest.split_once('"'))
        .map(|(id, _)| id.to_owned());
    match id {
        Some(id) => svg.replace(&id, &format!("{id}-{nth}")),
        None => svg,
    }
}

fn raster(
    renderer: &SvgRenderer,
    svg: &ParsedSvg,
    (width, height): (f32, f32),
    scale: f32,
) -> Result<Arc<RenderImage>, Failure> {
    let device = |side: f32| DevicePixels((side * scale).ceil() as i32);
    let exact = SvgSize::ExactSize(size(device(width), device(height)));
    renderer
        .render_parsed(svg, exact)
        .map_err(|error| Failure::Other(error.to_string()))
}

/// O `merman` mede o texto com quem vai desenhá-lo.
fn measure(renderer: SvgRenderer) -> Measure {
    Arc::new(move |text, font| {
        let font = SvgTextFont {
            family: &font.family,
            size: font.size,
            weight: &font.weight,
            style: &font.style,
        };
        renderer.measure_text_width(text, &font).ok().map(f64::from)
    })
}

impl Diagrams {
    /// Quantos desenhos estão guardados. Para os testes.
    pub fn len(&self) -> usize {
        self.cache.len()
    }

    pub fn is_empty(&self) -> bool {
        self.cache.is_empty()
    }

    /// Os corpos que não foram desenhados, e por quê. Para os testes.
    pub fn failures(&self) -> Vec<(String, Failure)> {
        self.cache
            .iter()
            .filter_map(|((body, _), entry)| match &entry.state {
                State::Failed(failure) => Some((body.clone(), failure.clone())),
                _ => None,
            })
            .collect()
    }

    /// Os próximos desenhos não terminam. Para os testes.
    pub fn hold(&mut self) {
        self.held = true;
    }

    /// Muda o tanto de memória das imagens guardadas. Para os testes.
    pub fn set_budget(&mut self, bytes: usize) {
        self.budget = bytes;
    }

    /// O tamanho natural do desenho pronto de `body`. Para os testes.
    pub fn natural_size(&self, body: &str) -> Option<(f32, f32)> {
        self.ready(body).map(|picture| picture.natural)
    }

    /// A largura em pixels da imagem pronta de `body`. Para os testes.
    pub fn image_width(&self, body: &str) -> Option<i32> {
        self.ready(body)
            .map(|picture| picture.image.size(0).width.0)
    }

    fn ready(&self, body: &str) -> Option<&Picture> {
        self.cache
            .iter()
            .filter(|((own, _), _)| own == body)
            .find_map(|(_, entry)| match &entry.state {
                State::Ready(picture) => Some(&**picture),
                _ => None,
            })
    }

    /// O que o bloco da aba `tab` mostra, pedindo o desenho se falta.
    pub(crate) fn shown(
        &mut self,
        tab: u64,
        block: &CodeBlock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Shown {
        self.tick(cx);
        let key = (block.body.clone(), view::palette(cx.theme(), cx));
        // Dentro de um embed a unidade é a do arquivo embutido, não a da nota.
        if block.editable {
            self.follow(tab, block, &key);
        }
        if block.body.trim().is_empty() {
            return Shown {
                failure: Some(Failure::Empty),
                ..Shown::default()
            };
        }
        self.request(&key, block.editing, window, cx);
        let (drawn, failure, slow) = self.pick(tab, block, key);
        Shown {
            picture: drawn.and_then(|key| self.picture(&key, window, cx)),
            failure,
            slow,
        }
    }

    /// De que corpo vem o desenho, o erro a mostrar e se a espera já é longa.
    fn pick(
        &mut self,
        tab: u64,
        block: &CodeBlock,
        key: Key,
    ) -> (Option<Key>, Option<Failure>, bool) {
        let slot = self
            .editing
            .get_mut(&tab)
            .filter(|slot| block.editing && slot.unit == block.unit);
        match (self.cache.get(&key).map(|entry| &entry.state), slot) {
            (Some(State::Ready(_)), slot) => {
                if let Some(slot) = slot {
                    slot.good = Some(key.clone());
                    slot.failure = None;
                }
                (Some(key), None, false)
            }
            (Some(State::Failed(failure)), slot) => {
                let good = slot.and_then(|slot| {
                    slot.failure = Some(failure.clone());
                    slot.good.clone()
                });
                // Só comentários: como no corpo vazio, não há o que mostrar.
                let good = good.filter(|_| *failure != Failure::Empty);
                (good, Some(failure.clone()), false)
            }
            (Some(State::Drawing { slow, .. }), Some(slot)) => {
                // Nem enquanto o corpo seguinte é desenhado.
                if slot.failure == Some(Failure::Empty) {
                    (None, None, *slow)
                } else {
                    (slot.good.clone(), slot.failure.clone(), *slow)
                }
            }
            // Trocar de tema não apaga o desenho enquanto o novo não chega.
            (Some(State::Drawing { slow, .. }), None) => {
                let other = self.cache.iter().find(|((body, _), entry)| {
                    *body == block.body && matches!(entry.state, State::Ready(_))
                });
                (other.map(|(key, _)| key.clone()), None, *slow)
            }
            (None, _) => (None, None, false),
        }
    }

    /// O cursor da aba está em `unit`. O bloco de que ele saiu pode estar fora da
    /// tela, onde [`Self::follow`] não o vê.
    fn cursor_moved(&mut self, tab: u64, unit: usize) {
        if self.editing.get(&tab).is_some_and(|slot| slot.unit != unit) {
            self.editing.remove(&tab);
        }
    }

    /// Esquece os desenhos que passaram do prazo, para tentar de novo.
    fn retry(&mut self) {
        self.cache
            .retain(|_, entry| !matches!(entry.state, State::Failed(Failure::TooSlow)));
    }

    /// Acompanha o bloco em edição da aba. O pedido de um corpo que ficou para
    /// trás é descartado.
    fn follow(&mut self, tab: u64, block: &CodeBlock, key: &Key) {
        let same = self
            .editing
            .get(&tab)
            .is_some_and(|slot| slot.unit == block.unit);
        if !block.editing {
            if same {
                self.editing.remove(&tab);
            }
            return;
        }
        if !same {
            let slot = Editing {
                unit: block.unit,
                key: key.clone(),
                good: None,
                failure: None,
            };
            self.editing.insert(tab, slot);
        } else if let Some(slot) = self.editing.get_mut(&tab)
            && slot.key != *key
        {
            let left = std::mem::replace(&mut slot.key, key.clone());
            let waiting = self.cache.get(&left);
            if waiting.is_some_and(|entry| matches!(entry.state, State::Drawing { .. })) {
                self.cache.remove(&left);
            }
        }
    }

    /// Pede o desenho de `key` se ninguém pediu ainda; `delayed` espera a pausa
    /// na digitação.
    fn request(&mut self, key: &Key, delayed: bool, window: &mut Window, cx: &mut Context<Self>) {
        let seen = self.frame;
        if let Some(entry) = self.cache.get_mut(key) {
            entry.seen = seen;
            // Fora do bloco ninguém espera a pausa de quem digita.
            if delayed || !matches!(entry.state, State::Drawing { delayed: true, .. }) {
                return;
            }
        }
        let scale = window.scale_factor() * app::settings(cx).appearance.zoom;
        let state = State::Drawing {
            delayed,
            slow: false,
            _task: Self::start(key.clone(), delayed, scale, self.held, cx),
        };
        self.cache.insert(key.clone(), Entry { state, seen });
        self.evict(window, cx);
    }

    fn start(key: Key, delayed: bool, scale: f32, held: bool, cx: &mut Context<Self>) -> Task<()> {
        let renderer = cx.svg_renderer();
        cx.spawn(async move |this, cx| {
            if delayed {
                cx.background_executor().timer(TYPING_PAUSE).await;
            }
            let waiting = key.clone();
            let _slow = this.update(cx, |_, cx| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SLOW).await;
                    this.update(cx, |this, cx| this.mark_slow(&waiting, cx))
                        .ok();
                })
            });
            if held {
                std::future::pending::<()>().await;
            }
            let (body, palette) = key.clone();
            let picture = cx
                .background_executor()
                .spawn(async move { paint(&renderer, &body, &palette, scale) })
                .await;
            this.update(cx, |this, cx| this.finish(&key, picture, cx))
                .ok();
        })
    }

    fn mark_slow(&mut self, key: &Key, cx: &mut Context<Self>) {
        if let Some(State::Drawing { slow, .. }) =
            self.cache.get_mut(key).map(|entry| &mut entry.state)
        {
            *slow = true;
            cx.notify();
        }
    }

    fn finish(&mut self, key: &Key, picture: Result<Picture, Failure>, cx: &mut Context<Self>) {
        // Um corpo que saiu do cache já não é mostrado por ninguém.
        if let Some(entry) = self.cache.get_mut(key) {
            entry.state =
                picture.map_or_else(State::Failed, |picture| State::Ready(Box::new(picture)));
            cx.notify();
        }
    }

    /// Gera a imagem na escala nova, fora da thread da interface.
    fn redraw(
        key: Key,
        svg: Arc<ParsedSvg>,
        natural: (f32, f32),
        scale: f32,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let renderer = cx.svg_renderer();
        cx.spawn(async move |this, cx| {
            let image = cx
                .background_executor()
                .spawn(async move { raster(&renderer, &svg, natural, scale) })
                .await;
            // Sem a nova, a atual fica.
            if let Ok(image) = image {
                this.update(cx, |this, cx| this.swap(&key, image, cx)).ok();
            }
        })
    }

    fn swap(&mut self, key: &Key, image: Arc<RenderImage>, cx: &mut Context<Self>) {
        if let Some(State::Ready(picture)) = self.cache.get_mut(key).map(|entry| &mut entry.state) {
            cx.drop_image(std::mem::replace(&mut picture.image, image), None);
            cx.notify();
        }
    }

    /// O desenho pronto de `key`; se o zoom ou o monitor mudaram, pede a imagem
    /// nova.
    fn picture(
        &mut self,
        key: &Key,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Visual> {
        let zoom = app::settings(cx).appearance.zoom;
        let scale = window.scale_factor() * zoom;
        let seen = self.frame;
        let entry = self.cache.get_mut(key)?;
        entry.seen = seen;
        let State::Ready(picture) = &mut entry.state else {
            return None;
        };
        if picture.scale != scale {
            picture.scale = scale;
            let svg = picture.svg.clone();
            picture.redraw = Some(Self::redraw(key.clone(), svg, picture.natural, scale, cx));
        }
        // Em pixels de tela inteiros, como a imagem: um tamanho quebrado a
        // esticaria, e o traço sairia borrado.
        let side = |natural: f32| (natural * scale).ceil() / window.scale_factor();
        Some(Visual {
            image: picture.image.clone(),
            width: side(picture.natural.0),
            height: side(picture.natural.1),
        })
    }

    /// Avança a contagem depois do quadro em curso.
    fn tick(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.ticking, true) {
            return;
        }
        let this = cx.weak_entity();
        cx.defer(move |cx| {
            this.update(cx, |this, _| {
                this.frame += 1;
                this.ticking = false;
            })
            .ok();
        });
    }

    /// A memória das imagens guardadas.
    fn bytes(&self) -> usize {
        let pixels = |entry: &Entry| match &entry.state {
            State::Ready(picture) => {
                let size = picture.image.size(0);
                size.width.0 as usize * size.height.0 as usize
            }
            _ => 0,
        };
        self.cache.values().map(pixels).sum::<usize>() * 4
    }

    /// Tira os há mais tempo fora da tela até caberem nos limites. Os do último
    /// quadro e os de um bloco em edição ficam: sem isso, uma tela com mais
    /// blocos que o limite os desenharia em círculo.
    fn evict(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        while self.cache.len() > CACHED || self.bytes() > self.budget {
            let held = |key: &Key| {
                self.editing
                    .values()
                    .any(|slot| slot.key == *key || slot.good.as_ref() == Some(key))
            };
            let oldest = self
                .cache
                .iter()
                .filter(|(key, entry)| entry.seen + 1 < self.frame && !held(key))
                .min_by_key(|(_, entry)| entry.seen)
                .map(|(key, _)| key.clone());
            let Some(entry) = oldest.and_then(|key| self.cache.remove(&key)) else {
                break;
            };
            if let State::Ready(picture) = entry.state {
                cx.drop_image(picture.image, Some(window));
            }
        }
    }

    /// Devolve a memória de vídeo quando a janela fecha ou o plugin desliga.
    fn release(&mut self, cx: &mut App) {
        for (_, entry) in self.cache.drain() {
            if let State::Ready(picture) = entry.state {
                cx.drop_image(picture.image, None);
            }
        }
    }
}

struct Host(Entity<Diagrams>);

impl BlockHost for Host {
    /// O editor se refaz quando um desenho chega.
    fn install(&self, tab: u64, editor: &Entity<MarkdownEditor>, cx: &mut App) {
        // Abrir a nota de novo dá outra chance ao que passou do prazo.
        self.0.update(cx, |diagrams, cx| {
            diagrams.retry();
            cx.observe(editor, move |diagrams, editor, cx| {
                diagrams.cursor_moved(tab, editor.read(cx).cursor_unit());
            })
            .detach();
        });
        let clicked = editor.downgrade();
        editor.update(cx, |editor, cx| {
            set_live_renderer(
                editor,
                "mermaid",
                &self.0,
                move |diagrams, block, window, cx| diagrams.view(tab, &clicked, block, window, cx),
            );
            cx.observe(&self.0, |editor, _, cx| editor.refresh_code_views(cx))
                .detach();
        });
    }

    fn keep_tabs(&self, tabs: &[u64], cx: &mut App) {
        self.0.update(cx, |diagrams, _| {
            diagrams.editing.retain(|tab, _| tabs.contains(tab));
        });
    }

    /// Sempre com as cores do tema claro, como o resto do HTML.
    fn exporters<'a>(&self, cx: &'a App) -> Vec<(&'static str, BlockExporter<'a>)> {
        let renderer = cx.svg_renderer();
        let palette = view::palette(&theme::light_theme(cx), cx);
        let count = Cell::new(0);
        let export = move |body: &str, _: &VaultPath| {
            let nth = count.replace(count.get() + 1);
            let (renderer, palette, body) = (renderer.clone(), palette.clone(), body.to_owned());
            BlockResult::Later(Box::new(move || match drawn(&renderer, &body, &palette) {
                Ok(svg) => BlockResult::Drawing {
                    svg: numbered(svg, nth),
                    label: view::label(&body).to_string(),
                },
                Err(failure) => BlockResult::Unavailable(view::sentence(&failure)),
            }))
        };
        vec![("mermaid", Box::new(export))]
    }

    fn entity(&self) -> AnyEntity {
        self.0.clone().into_any()
    }
}
