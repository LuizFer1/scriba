//! O quadro de uma aba: o desenho lido do texto da nota, a câmera e as imagens.
//! Ver não muda o arquivo; um gesto que muda a cena é escrito no texto.

mod camera;
mod clipboard;
mod export_dialog;
mod gestures;
mod link;
mod menu;
mod pictures;
mod style_panel;
mod text_edit;
mod toolbar;
mod view;

pub use camera::Camera;

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;
use scriba_shell::i18n::{t, tf};
use scriba_shell::theme::metrics::{DRAW_PANEL_BOTTOM, DRAW_PANEL_TOP};
use scriba_shell::workspace::file_kinds::FileView;
use scriba_shell::workspace::note_view::NoteView;
use scriba_shell::workspace::panels::PanelContext;
use serde_json::Value;

use crate::edit::Editor;
use crate::files::{self, Contents, Files};
use crate::paint::{Rect, Theme};
use crate::scene::{Error, Scene};
use camera::ZOOM_STEP;
use pictures::Layer;

pub(crate) use view::{KEY_CONTEXT, bind_keys};

/// Depois do último passo de zoom, as imagens novas são pintadas.
const SETTLE: Duration = Duration::from_millis(100);
/// A distância entre os pontos da grade num desenho que não a diz.
const GRID: f64 = 20.;
/// Pontos mais juntos que isto na tela viram um borrão, e milhares por quadro:
/// pula de cinco em cinco.
const GRID_APART: f32 = 16.;

/// O desenho lido.
struct Sheet {
    /// A cena e os gestos sobre ela.
    editor: Editor,
    layers: Vec<Layer>,
    theme: Theme,
    /// A revisão do texto que esta cena diz.
    revision: u64,
    /// A distância da grade, se o desenho a pede.
    grid: Option<f64>,
    /// Os arquivos que o desenho cita, e onde foram achados.
    names: Vec<String>,
    files: Files,
    /// O que há neles, lido com o desenho: um gesto não volta ao disco.
    contents: Arc<Contents>,
}

impl Sheet {
    /// Leva os bytes que só o de antes tinha: o refazer pode trazer de volta
    /// uma imagem que a cena lida de novo não cita.
    fn keep_contents(&mut self, old: &Sheet, context: &PanelContext, cx: &App) {
        let gone = old.contents.iter();
        let gone: Vec<_> = gone
            .filter(|(name, _)| !self.names.contains(name))
            .collect();
        if gone.is_empty() {
            return;
        }
        for (name, bytes) in gone {
            self.names.push(name.clone());
            Arc::make_mut(&mut self.contents).insert(name.clone(), bytes.clone());
        }
        self.files = files::locate(&self.names, context, cx);
    }
}

fn grid(scene: &Scene) -> Option<f64> {
    let asked = scene.app_state.get("gridModeEnabled");
    let size = scene.app_state.get("gridSize").and_then(Value::as_f64);
    (asked == Some(&Value::Bool(true))).then(|| size.filter(|size| *size >= 1.).unwrap_or(GRID))
}

/// A distância na tela entre os pontos de uma grade de `grid`.
fn dot_step(grid: f64, zoom: f64) -> f32 {
    let mut step = (grid * zoom) as f32;
    while step > 0. && step < GRID_APART {
        step *= 5.;
    }
    step
}

pub struct Board {
    note: Entity<NoteView>,
    context: PanelContext,
    focus: FocusHandle,
    shows_text: bool,
    sheet: Option<Result<Sheet, Error>>,
    /// A revisão do texto e o tema do desenho pedido.
    asked: Option<(u64, Theme)>,
    loading: Option<Task<()>>,
    /// Quantas vezes um gesto mudou a cena.
    edits: u64,
    /// Há um gesto por escrever no texto, depois de uma pausa.
    unsaved: Option<Task<()>>,
    /// O texto tem o gesto em curso como se tivesse acabado.
    ahead: bool,
    /// O desenho passou do que se abre de novo, e o aviso já foi dado.
    refused: bool,
    /// O campo do texto sendo escrito.
    field: Option<text_edit::Field>,
    panel: style_panel::Panel,
    camera: Camera,
    /// O desenho já foi enquadrado ao abrir.
    fitted: bool,
    /// Onde o quadro está na janela.
    bounds: Bounds<Pixels>,
    /// Os pixels de tela por pixel da interface.
    density: f64,
    /// Onde o arrasto da vista passou por último.
    dragging: Option<Point<Pixels>>,
    space: bool,
    painting: Option<Task<()>>,
    /// O zoom acabou de mudar: as imagens antigas ficam esticadas.
    settling: Option<Task<()>>,
    _subscriptions: [Subscription; 3],
}

pub(crate) fn open(
    note: &Entity<NoteView>,
    context: &PanelContext,
    window: &mut Window,
    cx: &mut App,
) -> Box<dyn FileView> {
    let (note, context) = (note.clone(), context.clone());
    Box::new(Host(cx.new(|cx| Board::new(note, context, window, cx))))
}

struct Host(Entity<Board>);

impl FileView for Host {
    fn view(&self) -> AnyView {
        self.0.clone().into()
    }

    fn shows_text(&self, cx: &App) -> bool {
        self.0.read(cx).shows_text
    }

    fn source_switch(&self) -> Option<(SharedString, SharedString)> {
        Some((t("draw.view.board"), t("draw.view.text")))
    }

    fn tab_menu(&self, menu: PopupMenu, cx: &App) -> PopupMenu {
        if self.0.read(cx).error().is_some() {
            return menu;
        }
        let board = self.0.clone();
        menu.item(
            PopupMenuItem::new(t("draw.export.menu")).on_click(move |_, window, cx| {
                board.update(cx, |board, cx| board.open_export(window, cx));
            }),
        )
    }

    fn status(&self, cx: &App) -> Vec<SharedString> {
        self.0.read(cx).status()
    }

    fn flush(&self, cx: &mut App) {
        self.0.update(cx, |board, cx| board.flush(cx));
    }

    fn toggle_source(&self, cx: &mut App) {
        self.0.update(cx, |board, cx| {
            board.close_field(cx);
            board.shows_text = !board.shows_text;
            cx.notify();
        });
    }

    fn focus(&self, window: &mut Window, cx: &mut App) {
        let board = self.0.read(cx);
        if board.shows_text {
            let note = board.note.clone();
            note.update(cx, |note, cx| note.focus(window, cx));
        } else {
            let focus = board.focus.clone();
            window.focus(&focus, cx);
        }
    }
}

impl Board {
    fn new(
        note: Entity<NoteView>,
        context: PanelContext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let editor = note.read(cx).editor().clone();
        let subscriptions = [
            cx.observe(&editor, |this: &mut Self, editor, cx| {
                let revision = editor.read(cx).revision();
                if this.asked.is_some_and(|(seen, _)| seen != revision) {
                    cx.notify();
                }
            }),
            // Uma imagem citada pode ter aparecido ou mudado de lugar.
            cx.observe(&context.index, |this: &mut Self, _, cx| this.relink(cx)),
            // Vale também para a janela desativada.
            cx.on_blur(&focus, window, Self::let_go),
        ];
        cx.on_release(|this, cx| this.drop_images(cx)).detach();
        Self {
            note,
            context,
            focus,
            shows_text: false,
            sheet: None,
            asked: None,
            loading: None,
            edits: 0,
            unsaved: None,
            ahead: false,
            refused: false,
            field: None,
            panel: style_panel::Panel::new(window, cx),
            camera: Camera::default(),
            fitted: false,
            bounds: Bounds::default(),
            density: 1.,
            dragging: None,
            space: false,
            painting: None,
            settling: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn camera(&self) -> Camera {
        self.camera
    }

    /// Por que o arquivo não abriu.
    pub fn error(&self) -> Option<Error> {
        self.sheet.as_ref()?.as_ref().err().copied()
    }

    /// Quantos elementos o quadro desenha.
    pub fn elements(&self) -> usize {
        self.layers().len()
    }

    /// Quantos deles têm imagem. Para os testes.
    pub fn painted(&self) -> usize {
        pictures::images(self.layers()).count()
    }

    /// A primeira imagem na tela. Para os testes.
    pub fn first_image(&self) -> Option<Arc<RenderImage>> {
        let first = pictures::images(self.layers()).next();
        first.map(|(image, _)| image.clone())
    }

    /// Quantos estão escolhidos.
    pub fn selected(&self) -> usize {
        match &self.sheet {
            Some(Ok(sheet)) => sheet.editor.selected().count(),
            _ => 0,
        }
    }

    /// O que a barra de estado diz: os escolhidos, se há, e o total.
    fn status(&self) -> Vec<SharedString> {
        let Some(Ok(_)) = &self.sheet else {
            return Vec::new();
        };
        let counted = |one, many, count: usize| {
            let key = if count == 1 { one } else { many };
            tf(key, &[("count", &count.to_string())])
        };
        let chosen = self.selected();
        let chosen =
            (chosen > 0).then(|| counted("draw.status.chosen_one", "draw.status.chosen", chosen));
        let total = counted(
            "draw.status.element",
            "draw.status.elements",
            self.elements(),
        );
        chosen.into_iter().chain([total]).collect()
    }

    fn busy(&self) -> bool {
        matches!(&self.sheet, Some(Ok(sheet)) if sheet.editor.busy())
    }

    fn layers(&self) -> &[Layer] {
        match &self.sheet {
            Some(Ok(sheet)) => &sheet.layers,
            _ => &[],
        }
    }

    fn size(&self) -> [f64; 2] {
        let size = self.bounds.size;
        [size.width, size.height].map(|side| f64::from(f32::from(side)))
    }

    /// Onde `at`, da janela, cai a partir do canto do quadro.
    fn local(&self, at: Point<Pixels>) -> [f64; 2] {
        let at = at - self.bounds.origin;
        [at.x, at.y].map(|side| f64::from(f32::from(side)))
    }

    fn drop_images(&mut self, cx: &mut App) {
        for (image, _) in pictures::images(self.layers()) {
            cx.drop_image(image.clone(), None);
        }
    }

    fn revision(&self, cx: &App) -> u64 {
        self.note.read(cx).editor().read(cx).revision()
    }

    /// Lê de novo se o texto ou o tema mudaram. No meio de um gesto, espera.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let wanted = (self.revision(cx), files::theme(cx));
        if self.asked != Some(wanted) && !self.busy() {
            self.asked = Some(wanted);
            self.load(wanted.1, cx);
        }
    }

    /// Do texto às camadas, fora da thread da interface. Até terminar, fica o
    /// desenho anterior.
    fn load(&mut self, theme: Theme, cx: &mut Context<Self>) {
        let (revision, edits) = (self.revision(cx), self.edits);
        // A cena já lida deste texto vale por ele: pode ter o que ainda não foi
        // escrito, ou não pôde ser. Um campo aberto continua por escrever.
        let known = match &self.sheet {
            Some(Ok(sheet)) if sheet.revision == revision => Some(sheet.editor.scene().clone()),
            _ => None,
        };
        let text = self.note.read(cx).text(cx);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { known.map_or_else(|| Scene::read(&text), Ok) });
            let sheet = match read.await {
                Err(error) => Err(error),
                Ok(scene) => {
                    let names = files::names(&scene);
                    let found =
                        this.update(cx, |this, cx| files::locate(&names, &this.context, cx));
                    let Ok(files) = found else {
                        return;
                    };
                    let prepared = cx.background_executor().spawn(async move {
                        let contents = Arc::new(files::contents(&files));
                        let layers = pictures::read(&scene, theme, &files::cached(&contents));
                        Sheet {
                            layers,
                            grid: grid(&scene),
                            editor: Editor::new(scene),
                            theme,
                            revision,
                            names,
                            files,
                            contents,
                        }
                    });
                    let mut sheet = prepared.await;
                    // Antes de enquadrar não há desenho na tela a manter.
                    let shown = |this: &mut Self, _: &mut Context<Self>| {
                        this.fitted.then(|| this.looking())
                    };
                    let Ok(shown) = this.update(cx, shown) else {
                        return;
                    };
                    // As imagens da vista são pintadas antes da troca, para o
                    // quadro não ficar vazio a cada mudança.
                    let painted = cx.background_executor().spawn(async move {
                        if let Some((view, scale)) = shown {
                            pictures::paint_now(&mut sheet.layers, view, scale);
                        }
                        sheet
                    });
                    Ok(painted.await)
                }
            };
            this.update(cx, |this, cx| this.show(sheet, edits, cx)).ok();
        }));
    }

    /// O índice mudou: se algum arquivo citado agora é achado em outro lugar,
    /// lê de novo.
    fn relink(&mut self, cx: &mut Context<Self>) {
        let Some(Ok(sheet)) = &self.sheet else {
            return;
        };
        if files::locate(&sheet.names, &self.context, cx) != sheet.files {
            self.asked = None;
            cx.notify();
        }
    }

    /// Troca o desenho pelo lido quando havia `edits` mudanças de gestos.
    fn show(&mut self, mut sheet: Result<Sheet, Error>, edits: u64, cx: &mut Context<Self>) {
        if let Some(Ok(old)) = &self.sheet {
            // Há um gesto em curso, ou um mudou a cena durante a leitura: ela
            // é refeita com ele.
            if old.editor.busy() || self.edits != edits {
                self.asked = None;
                cx.notify();
                return;
            }
            if let Ok(sheet) = &mut sheet {
                let same_text = old.revision == sheet.revision;
                sheet.editor.keep(&old.editor, same_text);
                if same_text {
                    sheet.keep_contents(old, &self.context, cx);
                }
            }
        }
        self.drop_images(cx);
        // A pintura em curso era das camadas que saíram.
        self.painting = None;
        self.sheet = Some(sheet);
        self.forget_preview();
        cx.notify();
    }

    /// O lugar do quadro na janela, sabido ao desenhar: enquadra o desenho ao
    /// abrir e pede as imagens que faltam. Devolve se a tela precisa de outro
    /// quadro.
    fn placed(&mut self, bounds: Bounds<Pixels>, density: f32, cx: &mut Context<Self>) -> bool {
        let changed = self.bounds != bounds;
        self.bounds = bounds;
        self.density = f64::from(density);
        let fit = !self.fitted && matches!(self.sheet, Some(Ok(_)));
        if fit {
            self.fit();
            self.fitted = true;
        }
        self.sharpen(cx);
        changed || fit
    }

    /// A parte da cena à vista e os pixels de tela por unidade dela.
    fn looking(&self) -> (Rect, f64) {
        let view = self.camera.visible(self.size());
        (view, self.camera.zoom * self.density)
    }

    fn sharpen(&mut self, cx: &mut Context<Self>) {
        if self.painting.is_some() || self.settling.is_some() {
            return;
        }
        let (view, scale) = self.looking();
        let Some(Ok(sheet)) = &self.sheet else {
            return;
        };
        let mut jobs = pictures::wanted(&sheet.layers, view, scale);
        if jobs.is_empty() {
            return;
        }
        // Uma pintura por vez: o que um gesto mudar enquanto ela corre vai na
        // seguinte, como estiver então.
        let around = pictures::copy(sheet.editor.scene(), &sheet.layers, &mut jobs);
        pictures::fade(&mut jobs, &sheet.editor.doomed().collect());
        let (theme, contents) = (sheet.theme, sheet.contents.clone());
        self.painting = Some(cx.spawn(async move |this, cx| {
            let painted = cx
                .background_executor()
                .spawn(async move {
                    let load = files::cached(&contents);
                    pictures::redraw(&mut jobs, &around, theme, &load);
                    pictures::run(jobs)
                })
                .await;
            this.update(cx, |this, cx| {
                let (view, _) = this.looking();
                if let Some(Ok(sheet)) = &mut this.sheet {
                    for gone in pictures::put(&mut sheet.layers, painted, view) {
                        cx.drop_image(gone, None);
                    }
                }
                this.painting = None;
                cx.notify();
            })
            .ok();
        }));
    }

    /// Mostra o desenho inteiro.
    fn fit(&mut self) {
        let bars = [DRAW_PANEL_TOP, DRAW_PANEL_BOTTOM].map(f64::from);
        self.camera = Camera::fit(pictures::bounds(self.layers()), self.size(), bars);
    }

    pub(crate) fn show_all(&mut self, cx: &mut Context<Self>) {
        let zoom = self.camera.zoom;
        self.fit();
        if self.camera.zoom != zoom {
            self.settle(cx);
        }
        cx.notify();
    }

    fn zoom_to(&mut self, zoom: f64, at: [f64; 2], cx: &mut Context<Self>) {
        let before = self.camera.zoom;
        self.camera.zoom_to(zoom, at);
        if self.camera.zoom != before {
            self.settle(cx);
        }
        cx.notify();
    }

    /// Zoom em torno do meio do quadro: os botões e o teclado.
    pub(crate) fn zoom_middle(&mut self, zoom: f64, cx: &mut Context<Self>) {
        let [width, height] = self.size();
        self.zoom_to(zoom, [width / 2., height / 2.], cx);
    }

    pub(crate) fn zoom_step(&mut self, up: bool, cx: &mut Context<Self>) {
        let factor = if up { ZOOM_STEP } else { 1. / ZOOM_STEP };
        self.zoom_middle(self.camera.zoom * factor, cx);
    }

    fn settle(&mut self, cx: &mut Context<Self>) {
        self.settling = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            this.update(cx, |this, cx| {
                this.settling = None;
                cx.notify();
            })
            .ok();
        }));
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use super::{GRID, GRID_APART, Scene, dot_step, grid};

    #[test]
    fn the_grid_shows_only_when_the_file_asks_for_it() {
        let read = |state: &str| {
            let text = format!(
                "{{\"type\": \"excalidraw\", \"elements\": [], \"appState\": {{{state}}}}}"
            );
            grid(&Scene::read(&text).unwrap())
        };
        assert_eq!(read(""), None);
        assert_eq!(read("\"gridSize\": 10"), None);
        assert_eq!(read("\"gridModeEnabled\": false, \"gridSize\": 10"), None);
        assert_eq!(
            read("\"gridModeEnabled\": true, \"gridSize\": 10"),
            Some(10.)
        );
        assert_eq!(read("\"gridModeEnabled\": true"), Some(GRID));
        assert_eq!(
            read("\"gridModeEnabled\": true, \"gridSize\": 0"),
            Some(GRID)
        );
    }

    #[test]
    fn dots_too_close_on_screen_skip_five_by_five() {
        assert_eq!(dot_step(20., 1.), 20.);
        assert_eq!(dot_step(20., 0.1), 50.);
        for (size, zoom) in [(1., 0.1), (1., 1.), (20., 0.5), (20., 30.)] {
            assert!(dot_step(size, zoom) >= GRID_APART, "{size} {zoom}");
        }
    }
}
