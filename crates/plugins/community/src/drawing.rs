//! Um conteúdo pedido a um plugin: quando pedir de novo, o que mostrar enquanto
//! isso e o que a pessoa faz nele. Serve a um bloco e a um painel.

use std::time::Duration;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use scriba_community::Failure;
use scriba_core::vault::VaultPath;
use scriba_plugin_api as api;
use scriba_shell::app::{self, zoomed};
use scriba_shell::i18n::{t, tf};
use scriba_shell::theme::metrics::TEXT_BODY;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::panels::PanelContext;

use crate::content::{Act, ContentView, Painter, Ready, problem};
use crate::service::{Answered, community};

/// Mudanças seguidas viram um pedido só, depois desta pausa.
const PAUSE: Duration = Duration::from_millis(300);
/// Uma resposta mais demorada que isto avisa que está a caminho.
const SLOW: Duration = Duration::from_millis(200);

/// O que está escrito no lugar de um conteúdo que não veio.
pub(crate) fn explain(name: &str, failure: &Failure) -> String {
    let key = match failure {
        Failure::Unfit(_) => "community.failed.unfit",
        Failure::Time => "community.failed.time",
        Failure::Memory => "community.failed.memory",
        Failure::Crashed(_) => "community.failed.crashed",
        Failure::Stopped => "community.failed.stopped",
    };
    tf(key, &[("name", name)]).to_string()
}

/// Do que uma resposta depende: se nada disto muda, ela continua valendo.
#[derive(Clone, PartialEq)]
pub(crate) struct Ask {
    pub source: api::Source,
    pub context: api::Context,
    /// Muda com o texto das notas, para quem pode lê-las.
    pub edits: u64,
    /// Quantas vezes o plugin pediu para se desenhar de novo.
    pub refreshed: u64,
}

/// O que o plugin respondeu, já pintado na thread dele.
type Outcome = Result<Result<Ready, String>, Failure>;

pub(crate) struct Drawing {
    plugin: String,
    panel: PanelContext,
    /// O pedido da resposta atual, ou da que está a caminho.
    asked: Option<Ask>,
    /// O próximo pedido, à espera da pausa.
    next: Option<(Ask, Task<()>)>,
    calling: Option<Task<()>>,
    slow: bool,
    answered: bool,
    problem: Option<SharedString>,
    view: Entity<ContentView>,
    _changes: [Subscription; 2],
}

impl Drawing {
    /// `text_size` é o tamanho do texto, sem zoom; sem ele, o das notas.
    pub(crate) fn new(
        plugin: &str,
        panel: PanelContext,
        text_size: Option<f32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let view = cx.new(|cx| ContentView::new(text_size, cx));
        Self {
            plugin: plugin.to_owned(),
            panel,
            asked: None,
            next: None,
            calling: None,
            slow: false,
            answered: false,
            problem: None,
            _changes: [
                cx.observe(&view, |_, _, cx| cx.notify()),
                cx.subscribe_in(&view, window, Self::act),
            ],
            view,
        }
    }

    pub(crate) fn content(&self) -> &Entity<ContentView> {
        &self.view
    }

    pub(crate) fn problem(&self) -> Option<SharedString> {
        self.problem.clone()
    }

    /// Pede de novo o que mudou: o primeiro pedido vai logo, os outros esperam
    /// a pausa, e nenhum passa na frente do que está a caminho.
    pub(crate) fn follow(&mut self, ask: Ask, window: &Window, cx: &mut Context<Self>) {
        if self.calling.is_some() {
            return;
        }
        let painter = Painter {
            renderer: cx.svg_renderer(),
            scale: window.scale_factor() * app::settings(cx).appearance.zoom,
        };
        if self.asked.as_ref() == Some(&ask) {
            self.next = None;
        } else if self.asked.is_none() {
            self.ask(ask, painter, cx);
        } else if self.next.as_ref().is_none_or(|(next, _)| *next != ask) {
            let pause = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PAUSE).await;
                this.update(cx, |this, cx| {
                    if let Some((ask, _)) = this.next.take() {
                        this.ask(ask, painter, cx);
                    }
                })
                .ok();
            });
            self.next = Some((ask, pause));
        }
    }

    fn ask(&mut self, ask: Ask, painter: Painter, cx: &mut Context<Self>) {
        let scale = painter.scale;
        let message = match &ask.source {
            api::Source::Panel(panel) => api::Message::Panel(panel.clone()),
            api::Source::Block(block) => api::Message::Block(block.clone()),
            _ => return,
        };
        let answer = self.call(message, ask.context.clone(), painter, cx);
        self.asked = Some(ask);
        self.calling = Some(cx.spawn(async move |this, cx| {
            let _slow = this.update(cx, |_, cx| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SLOW).await;
                    this.update(cx, |this, cx| {
                        this.slow = true;
                        cx.notify();
                    })
                    .ok();
                })
            });
            let outcome = match answer {
                Some(answer) => answer.wait().await,
                None => Err(Failure::Stopped),
            };
            this.update(cx, |this, cx| {
                this.calling = None;
                this.slow = false;
                this.receive(outcome, scale, cx);
            })
            .ok();
        }));
    }

    /// Chama o plugin e pinta o que ele responder.
    fn call(
        &self,
        message: api::Message,
        context: api::Context,
        painter: Painter,
        cx: &App,
    ) -> Option<Answered<Result<Ready, String>>> {
        let paint = move |reply: api::Reply| match reply.error {
            Some(why) => Err(why),
            None => Ok(painter.paint(reply.content.unwrap_or_default())),
        };
        let community = community(cx)?;
        let community = community.read(cx);
        Some(community.call(&self.plugin, message, context, paint, cx))
    }

    fn receive(&mut self, outcome: Outcome, scale: f32, cx: &mut Context<Self>) {
        self.answered = true;
        self.problem = match outcome {
            Ok(Ok(ready)) => {
                self.view.update(cx, |view, cx| view.set(ready, scale, cx));
                None
            }
            Ok(Err(why)) => Some(format!("{}: {why}", self.name(cx)).into()),
            Err(failure) => Some(explain(&self.name(cx), &failure).into()),
        };
        cx.notify();
    }

    fn name(&self, cx: &App) -> String {
        let community = community(cx);
        community.map_or_else(
            || self.plugin.clone(),
            |community| community.read(cx).name(&self.plugin),
        )
    }

    fn act(
        &mut self,
        view: &Entity<ContentView>,
        act: &Act,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match act {
            Act::Note(note) => open_note(&self.panel, note, window, cx),
            Act::Used { part, value } => {
                let Some(Ask {
                    source, context, ..
                }) = self.asked.clone()
                else {
                    return;
                };
                let event = api::Event::new(source, part, value.clone());
                let scale = view.read(cx).scale();
                let renderer = cx.svg_renderer();
                let painter = Painter { renderer, scale };
                let answer = self.call(api::Message::Event(event), context, painter, cx);
                cx.spawn(async move |this, cx| {
                    if let Some(answer) = answer {
                        let outcome = answer.wait().await;
                        this.update(cx, |this, cx| this.receive(outcome, scale, cx))
                            .ok();
                    }
                })
                .detach();
            }
        }
    }

    /// Quem desenha pede de novo no próximo quadro.
    fn retry(&mut self, cx: &mut Context<Self>) {
        self.asked = None;
        self.problem = None;
        self.answered = false;
        cx.notify();
    }

    /// O que há para mostrar agora: o conteúdo, o aviso de que falhou ou o de
    /// que está demorando.
    pub(crate) fn shown(&self, interactive: bool, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.view
            .update(cx, |view, _| view.set_interactive(interactive));
        if let Some(text) = self.problem.clone() {
            let this = cx.weak_entity();
            let retry = move |_: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| this.retry(cx)).ok();
            };
            Some(problem(text, interactive.then_some(retry), cx))
        } else if self.answered {
            Some(self.view.clone().into_any_element())
        } else {
            self.slow.then(|| waiting(cx))
        }
    }
}

fn waiting(cx: &App) -> AnyElement {
    div()
        .debug_selector(|| "plugin-waiting".to_owned())
        .text_size(zoomed(cx, TEXT_BODY))
        .text_color(cx.theme().muted_foreground)
        .child(t("community.waiting"))
        .into_any_element()
}

/// Uma linha sem altura que conta a `changed` a largura que ela tem, sem zoom,
/// quando não é a `known`.
pub(crate) fn measure(
    known: Option<f32>,
    changed: impl FnOnce(f32, &mut App) + 'static,
    cx: &App,
) -> impl IntoElement {
    let zoom = app::settings(cx).appearance.zoom;
    let probe = canvas(
        move |bounds, window, cx| {
            let width = (f32::from(bounds.size.width) / zoom).floor();
            if known != Some(width) {
                window.defer(cx, move |_, cx| changed(width, cx));
            }
        },
        |_, _, _, _| {},
    );
    probe.absolute().w_full().h(px(0.))
}

/// Abre a nota que o plugin citou, pelo nome que ela tem no disco: por outro,
/// uma de pasta excluída não pareceria uma.
fn open_note(panel: &PanelContext, note: &str, window: &mut Window, cx: &mut App) {
    let Ok(path) = VaultPath::new(note) else {
        return;
    };
    let workspace = panel.workspace.clone();
    window.defer(cx, move |window, cx| {
        let open = |workspace: &mut Workspace, cx: &mut Context<Workspace>| {
            let real = workspace
                .fs(cx)
                .and_then(|fs| fs.vault().real_path(&path).ok());
            if let Some(real) = real {
                workspace.open_note(&real, false, window, cx);
            }
        };
        workspace.update(cx, open).ok();
    });
}
