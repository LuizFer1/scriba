//! O quadro de uma aba: o desenho lido do texto da nota, a câmera e as imagens.
//! Ver não muda o arquivo.

mod camera;
mod pictures;
mod view;

pub use camera::Camera;

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use scriba_shell::workspace::file_kinds::FileView;
use scriba_shell::workspace::note_view::NoteView;
use scriba_shell::workspace::panels::PanelContext;
use serde_json::Value;

use crate::files::{self, Files};
use crate::paint::Theme;
use crate::scene::{Error, Scene};
use camera::ZOOM_STEP;
use pictures::Layer;

pub(crate) use view::bind_keys;

/// Depois do último passo de zoom, as imagens novas são pintadas.
const SETTLE: Duration = Duration::from_millis(100);
/// A distância entre os pontos da grade num desenho que não a diz.
const GRID: f64 = 20.;

/// O desenho lido.
struct Sheet {
    layers: Vec<Layer>,
    /// A distância da grade, se o desenho a pede.
    grid: Option<f64>,
    /// Os arquivos que o desenho cita, e onde foram achados.
    names: Vec<String>,
    files: Files,
}

fn grid(scene: &Scene) -> Option<f64> {
    let asked = scene.app_state.get("gridModeEnabled");
    let size = scene.app_state.get("gridSize").and_then(Value::as_f64);
    (asked == Some(&Value::Bool(true))).then(|| size.filter(|size| *size >= 1.).unwrap_or(GRID))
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
    _subscriptions: [Subscription; 2],
}

pub(crate) fn open(
    note: &Entity<NoteView>,
    context: &PanelContext,
    _: &mut Window,
    cx: &mut App,
) -> Box<dyn FileView> {
    let (note, context) = (note.clone(), context.clone());
    Box::new(Host(cx.new(|cx| Board::new(note, context, cx))))
}

struct Host(Entity<Board>);

impl FileView for Host {
    fn view(&self) -> AnyView {
        self.0.clone().into()
    }

    fn shows_text(&self, cx: &App) -> bool {
        self.0.read(cx).shows_text
    }

    fn toggle_source(&self, cx: &mut App) {
        self.0.update(cx, |board, cx| {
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
    fn new(note: Entity<NoteView>, context: PanelContext, cx: &mut Context<Self>) -> Self {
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
        ];
        cx.on_release(|this, cx| this.drop_images(cx)).detach();
        Self {
            note,
            context,
            focus: cx.focus_handle(),
            shows_text: false,
            sheet: None,
            asked: None,
            loading: None,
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

    /// Quantos elementos o quadro desenha. Para os testes.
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

    /// Lê de novo se o texto ou o tema mudaram.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let revision = self.note.read(cx).editor().read(cx).revision();
        let wanted = (revision, files::theme(cx));
        if self.asked != Some(wanted) {
            self.asked = Some(wanted);
            self.load(wanted.1, cx);
        }
    }

    /// Do texto às camadas, fora da thread da interface. Até terminar, fica o
    /// desenho anterior.
    fn load(&mut self, theme: Theme, cx: &mut Context<Self>) {
        let text = self.note.read(cx).text(cx);
        self.loading = Some(cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { Scene::read(&text) });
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
                        let layers = pictures::read(&scene, theme, &files::load(&files));
                        Sheet {
                            layers,
                            grid: grid(&scene),
                            names,
                            files,
                        }
                    });
                    Ok(prepared.await)
                }
            };
            this.update(cx, |this, cx| this.show(sheet, cx)).ok();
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

    fn show(&mut self, sheet: Result<Sheet, Error>, cx: &mut Context<Self>) {
        self.drop_images(cx);
        // A pintura em curso era das camadas que saíram.
        self.painting = None;
        self.sheet = Some(sheet);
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

    fn sharpen(&mut self, cx: &mut Context<Self>) {
        if self.painting.is_some() || self.settling.is_some() {
            return;
        }
        let view = self.camera.visible(self.size());
        let scale = self.camera.zoom * self.density;
        let jobs = pictures::wanted(self.layers(), view, scale);
        if jobs.is_empty() {
            return;
        }
        self.painting = Some(cx.spawn(async move |this, cx| {
            let painted = cx
                .background_executor()
                .spawn(async move { pictures::run(jobs) })
                .await;
            this.update(cx, |this, cx| {
                let view = this.camera.visible(this.size());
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
        self.camera = Camera::fit(pictures::bounds(self.layers()), self.size());
    }

    fn show_all(&mut self, cx: &mut Context<Self>) {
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
    fn zoom_middle(&mut self, zoom: f64, cx: &mut Context<Self>) {
        let [width, height] = self.size();
        self.zoom_to(zoom, [width / 2., height / 2.], cx);
    }

    fn zoom_step(&mut self, up: bool, cx: &mut Context<Self>) {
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
