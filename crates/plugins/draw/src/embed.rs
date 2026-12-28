//! O desenho dentro de uma nota e na exportação. Na nota é uma imagem só, na
//! largura do texto ou na pedida depois de `|`, pintada fora da thread da
//! interface; enquanto a nova não chega, fica a anterior.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use scriba_core::blocks::BlockResult;
use scriba_core::vault::VaultPath;
use scriba_shell::app::{self, zoomed};
use scriba_shell::editor::{EmbedFile, EmbedRenderer};
use scriba_shell::i18n::t;
use scriba_shell::theme::metrics::{DIAGRAM_NOTE_TEXT, SPACE_1};
use scriba_shell::workspace::panels::PanelContext;

use crate::files::{self, Files};
use crate::paint::{MAX_SIDE, Theme, most_zoom, outline_svg, parse, render, svg, trimmed};
use crate::scene::{Element, Error, Scene};

/// Um mesmo arquivo com outra largura ou outro tema é outra imagem.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    path: VaultPath,
    dark: bool,
    /// A largura pedida com `|`.
    width: Option<u32>,
}

/// A imagem, com o tamanho na tela.
#[derive(Clone)]
struct Picture {
    image: Arc<RenderImage>,
    width: f32,
    height: f32,
}

#[derive(Clone)]
enum Drawn {
    Picture(Picture),
    Empty,
    Failed(Error),
    /// O arquivo foi lido, mas não virou imagem.
    Unpainted,
}

/// Com o que a imagem é pintada, além do texto do arquivo.
#[derive(Clone, Copy, PartialEq)]
struct Sizing {
    /// Os pixels de tela por pixel da interface.
    density: f32,
    zoom: f32,
    /// A largura do texto da nota.
    column: f32,
}

struct Entry {
    text: Arc<str>,
    sizing: Sizing,
    /// Os arquivos que o desenho cita, e onde foram achados.
    linked: (Vec<String>, Files),
    /// As abas que o mostraram.
    tabs: HashSet<u64>,
    drawn: Option<Drawn>,
    task: Option<Task<()>>,
}

/// Os desenhos embutidos de uma janela.
pub struct Embeds {
    panel: PanelContext,
    cache: HashMap<Key, Entry>,
}

/// A imagem da cena, na largura pedida ou na dela, sem passar da do texto.
fn paint(scene: &Scene, theme: Theme, files: &Files, width: Option<u32>, sizing: Sizing) -> Drawn {
    let elements: Vec<&Element> = scene
        .elements
        .iter()
        .filter(|one| !one.is_deleted)
        .collect();
    if elements.is_empty() {
        return Drawn::Empty;
    }
    let drawing = svg(scene, &elements, theme, &files::load(files));
    let Some(tree) = parse(&drawing) else {
        return Drawn::Unpainted;
    };
    let size = trimmed(&tree);
    let natural = size.width * f64::from(sizing.zoom);
    let wanted = width.map_or(natural, f64::from);
    let wanted = wanted.min(f64::from(sizing.column)).max(1.);
    let zoom = wanted / size.width * f64::from(sizing.density);
    let Some(pixels) = render(&tree, zoom, Some(size)) else {
        return Drawn::Unpainted;
    };
    // Um pixel da imagem para cada um da tela: não há o que reamostrar.
    let most = (MAX_SIDE / size.width.max(size.height)).min(most_zoom(&tree));
    let [width, height] = if zoom <= most {
        [pixels.width(), pixels.height()].map(|side| side as f32 / sizing.density)
    } else {
        [wanted, wanted * size.height / size.width].map(|side| side as f32)
    };
    match files::resizable_image(pixels) {
        Some(image) => Drawn::Picture(Picture {
            image,
            width,
            height,
        }),
        None => Drawn::Unpainted,
    }
}

impl Embeds {
    pub(crate) fn new(panel: PanelContext, cx: &mut Context<Self>) -> Self {
        cx.on_release(Self::release).detach();
        // Uma imagem citada pode ter aparecido ou mudado de lugar.
        cx.observe(&panel.index, |this: &mut Self, _, cx| this.relink(cx))
            .detach();
        Self {
            panel,
            cache: HashMap::new(),
        }
    }

    pub(crate) fn panel(&self) -> &PanelContext {
        &self.panel
    }

    /// Quem desenha os embutidos da aba `tab`.
    pub(crate) fn renderer(embeds: &Entity<Self>, tab: u64) -> EmbedRenderer {
        let embeds = embeds.clone();
        Rc::new(move |file: &EmbedFile, window: &mut Window, cx: &mut App| {
            embeds.update(cx, |embeds, cx| embeds.view(tab, file, window, cx))
        })
    }

    /// A largura e a altura na tela das imagens prontas de `path`. Para os
    /// testes.
    pub fn sizes(&self, path: &VaultPath) -> Vec<(f32, f32)> {
        let own = self.cache.iter().filter(|(key, _)| key.path == *path);
        own.filter_map(|(_, entry)| match &entry.drawn {
            Some(Drawn::Picture(picture)) => Some((picture.width, picture.height)),
            _ => None,
        })
        .collect()
    }

    /// A imagem pronta de `path`. Para os testes.
    pub fn image(&self, path: &VaultPath) -> Option<Arc<RenderImage>> {
        let own = self.cache.iter().filter(|(key, _)| key.path == *path);
        own.filter_map(|(_, entry)| match &entry.drawn {
            Some(Drawn::Picture(picture)) => Some(picture.image.clone()),
            _ => None,
        })
        .next()
    }

    /// Esquece o que só abas fechadas mostravam.
    pub(crate) fn keep(&mut self, tabs: &HashSet<u64>, cx: &mut Context<Self>) {
        self.cache.retain(|_, entry| {
            entry.tabs.retain(|tab| tabs.contains(tab));
            let used = !entry.tabs.is_empty();
            if !used && let Some(Drawn::Picture(picture)) = entry.drawn.take() {
                cx.drop_image(picture.image, None);
            }
            used
        });
    }

    fn release(&mut self, cx: &mut App) {
        for (_, entry) in self.cache.drain() {
            if let Some(Drawn::Picture(picture)) = entry.drawn {
                cx.drop_image(picture.image, None);
            }
        }
    }

    /// O que há de `key` para mostrar, pedindo outra imagem se o arquivo, o
    /// zoom, o monitor ou a largura do texto mudaram.
    fn drawn(
        &mut self,
        tab: u64,
        key: &Key,
        text: Arc<str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Drawn> {
        let settings = app::settings(cx);
        let zoom = settings.appearance.zoom;
        let sizing = Sizing {
            density: window.scale_factor(),
            zoom,
            column: settings.editor.max_line_width * zoom,
        };
        let stale = self.cache.get(key).is_none_or(|entry| {
            entry.sizing != sizing || (!Arc::ptr_eq(&entry.text, &text) && entry.text != text)
        });
        let entry = self.cache.entry(key.clone()).or_insert_with(|| Entry {
            text: text.clone(),
            sizing,
            linked: Default::default(),
            tabs: HashSet::new(),
            drawn: None,
            task: None,
        });
        entry.tabs.insert(tab);
        // O mesmo texto relido: da próxima vez basta comparar o ponteiro.
        entry.text = text.clone();
        if stale {
            entry.sizing = sizing;
            entry.task = Some(Self::start(key.clone(), text, sizing, cx));
        }
        entry.drawn.clone()
    }

    fn start(key: Key, text: Arc<str>, sizing: Sizing, cx: &mut Context<Self>) -> Task<()> {
        let theme = files::theme(cx);
        cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { Scene::read(&text) });
            let drawn = match read.await {
                Err(error) => Drawn::Failed(error),
                Ok(scene) => {
                    let names = files::names(&scene);
                    let found = this.update(cx, |this, cx| {
                        let files = files::locate(&names, &this.panel, cx);
                        if let Some(entry) = this.cache.get_mut(&key) {
                            entry.linked = (names, files.clone());
                        }
                        files
                    });
                    let Ok(files) = found else {
                        return;
                    };
                    let width = key.width;
                    let painted = cx
                        .background_executor()
                        .spawn(async move { paint(&scene, theme, &files, width, sizing) });
                    painted.await
                }
            };
            this.update(cx, |this, cx| this.finish(&key, drawn, cx))
                .ok();
        })
    }

    /// O índice mudou: pinta de novo os que agora acham outro arquivo.
    fn relink(&mut self, cx: &mut Context<Self>) {
        let mut moved = false;
        for entry in self.cache.values_mut() {
            let (names, files) = &entry.linked;
            if files::locate(names, &self.panel, cx) != *files {
                // Sem texto guardado, o próximo quadro pede outra imagem.
                entry.text = Arc::from("");
                moved = true;
            }
        }
        if moved {
            cx.notify();
        }
    }

    fn finish(&mut self, key: &Key, drawn: Drawn, cx: &mut Context<Self>) {
        let Some(entry) = self.cache.get_mut(key) else {
            return;
        };
        if let Some(Drawn::Picture(old)) = entry.drawn.replace(drawn) {
            cx.drop_image(old.image, None);
        }
        cx.notify();
    }

    /// Enquanto a imagem de `key` não chega, uma pronta do mesmo arquivo, com
    /// outra largura ou outro tema.
    fn earlier(&self, key: &Key) -> Option<Drawn> {
        let ready = self.cache.iter().filter(|(own, entry)| {
            own.path == key.path && matches!(entry.drawn, Some(Drawn::Picture(_)))
        });
        let closest = ready.max_by_key(|(own, _)| (own.width == key.width, own.dark == key.dark));
        closest?.1.drawn.clone()
    }

    fn view(
        &mut self,
        tab: u64,
        file: &EmbedFile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let written = SharedString::from(format!("![[{}]]", file.target));
        let found = file.path.clone().and_then(|path| {
            let fs = self.panel.vault.read(cx).fs.as_ref()?;
            let text = self
                .panel
                .index
                .read(cx)
                .data()
                .embedded(fs.vault(), &path)?;
            Some((path, text))
        });
        let Some((path, text)) = found else {
            return note(written, "draw-embed-missing", cx);
        };
        let key = Key {
            path: path.clone(),
            dark: files::theme(cx) == Theme::Dark,
            width: file.label.trim().parse().ok(),
        };
        let drawn = self.drawn(tab, &key, text, window, cx);
        let shown = match drawn.or_else(|| self.earlier(&key)) {
            None => note(written, "draw-embed-waiting", cx),
            Some(Drawn::Empty) => note(t("draw.embed.empty"), "draw-embed-empty", cx),
            Some(Drawn::Failed(error)) => note(files::reason(error), "draw-embed-error", cx),
            Some(Drawn::Unpainted) => note(t("draw.unpainted"), "draw-embed-unpainted", cx),
            Some(Drawn::Picture(picture)) => image(picture),
        };
        let workspace = self.panel.workspace.clone();
        div()
            .w_full()
            // O clique não leva o cursor à linha: o desenho sumiria antes do
            // segundo.
            .on_mouse_down(MouseButton::Left, move |event, window, cx| {
                cx.stop_propagation();
                if event.click_count == 2 {
                    workspace
                        .update(cx, |workspace, cx| {
                            workspace.open_note(&path, false, window, cx)
                        })
                        .ok();
                }
            })
            .child(shown)
            .into_any_element()
    }
}

/// Um aviso no lugar do desenho.
fn note(text: SharedString, selector: &'static str, cx: &App) -> AnyElement {
    div()
        .debug_selector(move || selector.to_owned())
        .py(px(SPACE_1))
        .text_size(zoomed(cx, DIAGRAM_NOTE_TEXT))
        .text_color(cx.theme().muted_foreground)
        .child(text)
        .into_any_element()
}

fn image(picture: Picture) -> AnyElement {
    div()
        .debug_selector(|| "draw-embed".to_owned())
        .relative()
        .w(px(picture.width))
        .max_w_full()
        .aspect_ratio(picture.width / picture.height)
        .child(
            img(ImageSource::Render(picture.image))
                .absolute()
                .size_full(),
        )
        .into_any_element()
}

/// O resultado de um embed na exportação: o desenho em contornos, no tema
/// claro. `nth` separa os ids de cada um na página.
pub(crate) fn export(
    body: &str,
    nth: usize,
    label: String,
    linked: impl FnOnce(&Scene) -> Files,
) -> BlockResult {
    let scene = match Scene::read(body) {
        Ok(scene) => scene,
        Err(error) => return BlockResult::Unavailable(files::reason(error).to_string()),
    };
    if scene.elements.iter().all(|one| one.is_deleted) {
        return BlockResult::Unavailable(t("draw.embed.empty").to_string());
    }
    let files = linked(&scene);
    let failed = t("export.unavailable").to_string();
    BlockResult::Later(Box::new(move || {
        let elements: Vec<&Element> = scene.elements.iter().collect();
        let prefix = format!("draw{nth}-");
        let load = files::load(&files);
        match outline_svg(&scene, &elements, Theme::Light, &load, &prefix) {
            Some(svg) => BlockResult::Drawing { svg, label },
            None => BlockResult::Unavailable(failed),
        }
    }))
}
