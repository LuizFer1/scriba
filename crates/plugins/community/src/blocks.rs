//! Os blocos de código que os plugins da comunidade desenham numa janela: quando
//! pedir de novo, o que mostrar enquanto isso e o que a pessoa faz neles.

use std::collections::{BTreeMap, HashMap};
use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_community::Failure;
use scriba_core::blocks::BlockResult;
use scriba_core::vault::VaultPath;
use scriba_plugin_api as api;
use scriba_shell::app::{self, zoomed};
use scriba_shell::editor::{CodeBlock, MarkdownEditor};
use scriba_shell::guests::keep;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::theme;
use scriba_shell::theme::metrics::TEXT_BODY;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::blocks::{
    BlockContext, BlockExporter, BlockHost, register_blocks, set_live_renderer,
};
use scriba_shell::workspace::panels::PanelContext;

use crate::content::{Act, ContentView, Painter, Ready, problem};
use crate::export;
use crate::service::{Answered, community};

/// Mudanças seguidas viram um pedido só, depois desta pausa.
const PAUSE: Duration = Duration::from_millis(300);
/// Uma resposta mais demorada que isto avisa que está a caminho.
const SLOW: Duration = Duration::from_millis(200);
/// Blocos guardados por janela, e os bytes que os desenhos deles ocupam. Os que
/// estão à vista não contam: ficam sempre.
const KEPT: usize = 64;
const KEPT_BYTES: usize = 128 * 1024 * 1024;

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

/// Onde um bloco está escrito.
#[derive(Clone, PartialEq)]
struct Place {
    tab: u64,
    /// A nota embutida de onde ele vem.
    origin: Option<VaultPath>,
    language: String,
}

/// Do que uma resposta depende: se nada disto muda, ela continua valendo.
#[derive(Clone, PartialEq)]
struct Ask {
    block: api::Block,
    context: api::Context,
    /// Quantas vezes o texto da nota mudou, para quem pode lê-la.
    edits: u64,
    /// Quantas vezes o plugin pediu para se desenhar de novo.
    refreshed: u64,
}

/// Um bloco na tela.
struct Slot {
    key: u64,
    place: Place,
    unit: usize,
    body: String,
    plugin: String,
    /// O último quadro em que apareceu.
    seen: u64,
    /// A largura que ele tem, sem zoom; só se sabe depois do primeiro quadro.
    width: Option<f32>,
    /// O pedido da resposta atual, ou da que está a caminho.
    asked: Option<Ask>,
    /// O próximo pedido, à espera da pausa.
    next: Option<(Ask, Task<()>)>,
    calling: Option<Task<()>>,
    slow: bool,
    answered: bool,
    problem: Option<SharedString>,
    view: Entity<ContentView>,
    _acts: Subscription,
}

/// O que o plugin respondeu, já pintado na thread dele.
type Outcome = Result<Result<Ready, String>, Failure>;

/// Um por janela.
pub struct Blocks {
    panel: PanelContext,
    slots: Vec<Slot>,
    last_key: u64,
    /// Conta os quadros em que algum bloco foi desenhado.
    frame: u64,
    ticking: bool,
    /// Quantas vezes o texto de cada aba mudou.
    edits: HashMap<u64, u64>,
}

pub(crate) fn register(cx: &mut Registrar) {
    register_blocks(cx, |context: &BlockContext, cx| {
        let community = community(cx);
        let languages = community.as_ref();
        let languages = languages.map(|community| community.read(cx).languages(cx));
        let panel = context.panel.clone();
        Box::new(Host {
            blocks: cx.new(|cx| {
                if let Some(community) = &community {
                    cx.observe(community, |_, _, cx| cx.notify()).detach();
                }
                Blocks {
                    panel,
                    slots: Vec::new(),
                    last_key: 0,
                    frame: 0,
                    ticking: false,
                    edits: HashMap::new(),
                }
            }),
            languages: languages.unwrap_or_default(),
        })
    });
}

fn painter(window: &Window, cx: &App) -> Painter {
    Painter {
        renderer: cx.svg_renderer(),
        scale: window.scale_factor() * app::settings(cx).appearance.zoom,
    }
}

/// Chama o plugin e pinta o que ele responder.
fn call(
    plugin: &str,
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
    Some(community.read(cx).call(plugin, message, context, paint, cx))
}

impl Blocks {
    /// O conteúdo de cada bloco, na ordem em que apareceram. Para os testes.
    pub fn contents(&self) -> Vec<Entity<ContentView>> {
        self.slots.iter().map(|slot| slot.view.clone()).collect()
    }

    /// O aviso de cada bloco que falhou. Para os testes.
    pub fn problems(&self) -> Vec<SharedString> {
        let problems = self.slots.iter().filter_map(|slot| slot.problem.clone());
        problems.collect()
    }

    /// A nota em que o bloco está.
    fn note(&self, place: &Place, cx: &App) -> Option<VaultPath> {
        if place.origin.is_some() {
            return place.origin.clone();
        }
        let workspace = self.panel.workspace.upgrade()?;
        let note = workspace.read(cx).tab(place.tab)?.note()?;
        Some(note.path.clone())
    }

    /// O lugar do bloco entre os guardados. O mesmo bloco continua o mesmo
    /// quando se escreve antes dele ou dentro dele.
    fn slot(
        &mut self,
        (tab, plugin): (u64, &str),
        block: &CodeBlock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> usize {
        let place = Place {
            tab,
            origin: block.origin.clone(),
            language: block.language.clone(),
        };
        let here = |slot: &Slot| slot.place == place;
        let same = |slot: &Slot| here(slot) && slot.body == block.body;
        let exact = |slot: &Slot| same(slot) && slot.unit == block.unit;
        let moved = |slot: &Slot| same(slot) && slot.seen != self.frame;
        let typed = |slot: &Slot| here(slot) && block.editing && slot.unit == block.unit;
        let distance = |(_, slot): &(usize, &Slot)| slot.unit.abs_diff(block.unit);
        let slots = || self.slots.iter().enumerate();
        let found = slots()
            .find(|(_, slot)| exact(slot))
            .or_else(|| slots().filter(|(_, slot)| moved(slot)).min_by_key(distance))
            .or_else(|| slots().find(|(_, slot)| typed(slot)))
            .map(|(ix, _)| ix);
        let ix = found.unwrap_or_else(|| {
            self.add(place, plugin, window, cx);
            self.slots.len() - 1
        });
        if let Some(slot) = self.slots.get_mut(ix) {
            slot.unit = block.unit;
            slot.seen = self.frame;
            slot.body.clone_from(&block.body);
        }
        ix
    }

    fn add(&mut self, place: Place, plugin: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.last_key += 1;
        let key = self.last_key;
        let view = cx.new(|cx| ContentView::new(None, cx));
        cx.observe(&view, |_, _, cx| cx.notify()).detach();
        let act = move |this: &mut Self,
                        _: &Entity<ContentView>,
                        act: &Act,
                        window: &mut Window,
                        cx: &mut Context<Self>| this.act(key, act, window, cx);
        let _acts = cx.subscribe_in(&view, window, act);
        self.slots.push(Slot {
            key,
            place,
            unit: 0,
            body: String::new(),
            plugin: plugin.to_owned(),
            seen: self.frame,
            width: None,
            asked: None,
            next: None,
            calling: None,
            slow: false,
            answered: false,
            problem: None,
            view,
            _acts,
        });
    }

    fn by_key(&mut self, key: u64) -> Option<&mut Slot> {
        self.slots.iter_mut().find(|slot| slot.key == key)
    }

    /// O pedido que o bloco faria agora; nada enquanto não se sabe a largura.
    fn wanted(&self, slot: &Slot, cx: &App) -> Option<Ask> {
        let mut block = api::Block::new(&slot.place.language, &slot.body);
        block.key = slot.key.to_string();
        block.width = slot.width?;
        let note = self.note(&slot.place, cx);
        let community = community(cx)?;
        let community = community.read(cx);
        let context = community.context(&slot.plugin, note.as_ref(), cx.theme(), cx)?;
        let edits = self.edits.get(&slot.place.tab).copied().unwrap_or_default();
        Some(Ask {
            block,
            // Quem não lê a nota não tem por que se refazer com ela.
            edits: context.note.as_ref().map_or(0, |_| edits),
            refreshed: community.refreshed(&slot.plugin),
            context,
        })
    }

    /// Pede de novo o que mudou: o primeiro pedido vai logo, os outros esperam
    /// a pausa, e nenhum passa na frente do que está a caminho.
    fn follow(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(slot) = self.slots.get(ix) else {
            return;
        };
        if slot.calling.is_some() {
            return;
        }
        let Some(ask) = self.wanted(slot, cx) else {
            return;
        };
        let (key, painter) = (slot.key, painter(window, cx));
        let Some(slot) = self.slots.get_mut(ix) else {
            return;
        };
        if slot.asked.as_ref() == Some(&ask) {
            slot.next = None;
        } else if slot.asked.is_none() {
            slot.ask(ask, painter, cx);
        } else if slot.next.as_ref().is_none_or(|(next, _)| *next != ask) {
            let pause = cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PAUSE).await;
                this.update(cx, |this, cx| {
                    if let Some(slot) = this.by_key(key)
                        && let Some((ask, _)) = slot.next.take()
                    {
                        slot.ask(ask, painter, cx);
                    }
                })
                .ok();
            });
            slot.next = Some((ask, pause));
        }
    }

    fn receive(&mut self, key: u64, outcome: Outcome, scale: f32, cx: &mut Context<Self>) {
        let Some(slot) = self.by_key(key) else {
            return;
        };
        slot.calling = None;
        slot.slow = false;
        slot.answered = true;
        slot.problem = None;
        match outcome {
            Ok(Ok(ready)) => slot.view.update(cx, |view, cx| view.set(ready, scale, cx)),
            other => {
                let plugin = slot.plugin.clone();
                let community = community(cx);
                let name = community.map_or(plugin.clone(), |it| it.read(cx).name(&plugin));
                let text = match other {
                    Err(failure) => explain(&name, &failure),
                    Ok(why) => format!("{name}: {}", why.err().unwrap_or_default()),
                };
                if let Some(slot) = self.by_key(key) {
                    slot.problem = Some(text.into());
                }
            }
        }
        cx.notify();
    }

    fn act(&mut self, key: u64, act: &Act, window: &mut Window, cx: &mut Context<Self>) {
        match act {
            Act::Note(note) => open_note(&self.panel, note, window, cx),
            Act::Used { part, value } => {
                let Some(slot) = self.by_key(key) else {
                    return;
                };
                let Some(Ask { block, context, .. }) = slot.asked.clone() else {
                    return;
                };
                let source = api::Source::Block(block);
                let event = api::Event::new(source, part, value.clone());
                let scale = slot.view.read(cx).scale();
                let renderer = cx.svg_renderer();
                let painter = Painter { renderer, scale };
                let plugin = slot.plugin.clone();
                let message = api::Message::Event(event);
                let answer = call(&plugin, message, context, painter, cx);
                cx.spawn(async move |this, cx| {
                    if let Some(answer) = answer {
                        let outcome = answer.wait().await;
                        this.update(cx, |this, cx| this.receive(key, outcome, scale, cx))
                            .ok();
                    }
                })
                .detach();
            }
        }
    }

    fn retry(&mut self, key: u64, cx: &mut Context<Self>) {
        if let Some(slot) = self.by_key(key) {
            slot.asked = None;
            slot.problem = None;
            slot.answered = false;
            cx.notify();
        }
    }

    fn measured(&mut self, key: u64, width: f32, cx: &mut Context<Self>) {
        if let Some(slot) = self.by_key(key)
            && slot.width != Some(width)
        {
            slot.width = Some(width);
            cx.notify();
        }
    }

    /// Avança a contagem depois do quadro em curso, e solta o que não aparece há
    /// mais tempo se passou do limite.
    fn tick(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.ticking, true) {
            return;
        }
        let this = cx.weak_entity();
        cx.defer(move |cx| {
            this.update(cx, |this, cx| {
                this.evict(cx);
                this.frame += 1;
                this.ticking = false;
            })
            .ok();
        });
    }

    fn evict(&mut self, cx: &App) {
        let frame = self.frame;
        let hidden = |slot: &&Slot| slot.seen != frame;
        loop {
            let away = || self.slots.iter().filter(hidden);
            let bytes: usize = away().map(|slot| slot.view.read(cx).bytes()).sum();
            if away().count() <= KEPT && bytes <= KEPT_BYTES {
                return;
            }
            let Some(oldest) = away().min_by_key(|slot| slot.seen).map(|slot| slot.key) else {
                return;
            };
            self.slots.retain(|slot| slot.key != oldest);
        }
    }

    /// O bloco na nota.
    fn view(
        &mut self,
        (tab, plugin): (u64, &str),
        editor: &WeakEntity<MarkdownEditor>,
        block: &CodeBlock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.tick(cx);
        let ix = self.slot((tab, plugin), block, window, cx);
        self.follow(ix, window, cx);
        let Some(slot) = self.slots.get(ix) else {
            return Empty.into_any_element();
        };
        let key = slot.key;
        slot.view
            .update(cx, |view, _| view.set_interactive(block.interactive));
        let shown = if let Some(text) = slot.problem.clone() {
            let this = cx.weak_entity();
            let retry = move |_: &mut Window, cx: &mut App| {
                this.update(cx, |this, cx| this.retry(key, cx)).ok();
            };
            Some(problem(text, block.interactive.then_some(retry), cx))
        } else if slot.answered {
            Some(slot.view.clone().into_any_element())
        } else {
            slot.slow.then(|| waiting(cx))
        };
        let (known, this) = (slot.width, cx.weak_entity());
        let zoom = app::settings(cx).appearance.zoom;
        let probe = canvas(
            move |bounds, window, cx| {
                let width = (f32::from(bounds.size.width) / zoom).floor();
                if known != Some(width) {
                    window.defer(cx, move |_, cx| {
                        this.update(cx, |this, cx| this.measured(key, width, cx))
                            .ok();
                    });
                }
            },
            |_, _, _, _| {},
        );
        let (clicked, unit) = (editor.clone(), block.unit);
        div()
            .id(("plugin-block", key))
            .debug_selector(|| "plugin-block".to_owned())
            .relative()
            .w_full()
            .min_h(zoomed(cx, TEXT_BODY))
            .child(probe.absolute().w_full().h(px(0.)))
            .children(shown)
            .when(block.editable && !block.editing, |this| {
                this.on_mouse_down(MouseButton::Left, move |_, window, cx| {
                    cx.stop_propagation();
                    clicked
                        .update(cx, |editor, cx| editor.enter_block(unit, window, cx))
                        .ok();
                })
            })
            .into_any_element()
    }
}

impl Slot {
    fn ask(&mut self, ask: Ask, painter: Painter, cx: &mut Context<Blocks>) {
        let (key, scale) = (self.key, painter.scale);
        let message = api::Message::Block(ask.block.clone());
        let answer = call(&self.plugin, message, ask.context.clone(), painter, cx);
        self.asked = Some(ask);
        self.calling = Some(cx.spawn(async move |this, cx| {
            let _slow = this.update(cx, |_, cx| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(SLOW).await;
                    this.update(cx, |this, cx| {
                        if let Some(slot) = this.by_key(key) {
                            slot.slow = true;
                            cx.notify();
                        }
                    })
                    .ok();
                })
            });
            let outcome = match answer {
                Some(answer) => answer.wait().await,
                None => Err(Failure::Stopped),
            };
            this.update(cx, |this, cx| this.receive(key, outcome, scale, cx))
                .ok();
        }));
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

/// Abre a nota que o plugin citou.
pub(crate) fn open_note(panel: &PanelContext, note: &str, window: &mut Window, cx: &mut App) {
    let Ok(path) = VaultPath::new(note) else {
        return;
    };
    let workspace = panel.workspace.clone();
    window.defer(cx, move |window, cx| {
        let open = |workspace: &mut Workspace, cx: &mut Context<Workspace>| {
            workspace.open_note(&path, false, window, cx);
        };
        workspace.update(cx, open).ok();
    });
}

struct Host {
    blocks: Entity<Blocks>,
    /// Cada linguagem com o plugin que a desenha.
    languages: BTreeMap<String, String>,
}

impl BlockHost for Host {
    fn install(&self, tab: u64, editor: &Entity<MarkdownEditor>, cx: &mut App) {
        if self.languages.is_empty() {
            return;
        }
        let clicked = editor.downgrade();
        editor.update(cx, |editor, cx| {
            for (language, plugin) in &self.languages {
                let (clicked, plugin) = (clicked.clone(), plugin.clone());
                let view = move |blocks: &mut Blocks,
                                 block: &CodeBlock,
                                 window: &mut Window,
                                 cx: &mut Context<Blocks>| {
                    blocks.view((tab, &plugin), &clicked, block, window, cx)
                };
                set_live_renderer(editor, language, &self.blocks, view);
            }
            cx.observe(&self.blocks, |editor, _, cx| editor.refresh_code_views(cx))
                .detach();
        });
    }

    fn keep_tabs(&self, tabs: &[u64], cx: &mut App) {
        self.blocks.update(cx, |blocks, _| {
            blocks.slots.retain(|slot| tabs.contains(&slot.place.tab));
            blocks.edits.retain(|tab, _| tabs.contains(tab));
        });
    }

    fn text_changed(&self, tab: u64, _: &str, cx: &mut App) {
        self.blocks.update(cx, |blocks, _| {
            *blocks.edits.entry(tab).or_default() += 1;
        });
    }

    /// Sempre com as cores do tema claro, como o resto do HTML.
    fn exporters<'a>(&self, cx: &'a App) -> Vec<(&'static str, BlockExporter<'a>)> {
        let export = |(language, plugin): (&String, &String)| {
            let light: Theme = theme::light_theme(cx);
            let (language, plugin) = (language.clone(), plugin.clone());
            let kept = keep(&language);
            let run = move |body: &str, note: &VaultPath| {
                let Some(community) = community(cx) else {
                    return scriba_shell::workspace::blocks::unavailable();
                };
                let community = community.read(cx);
                let name = community.name(&plugin);
                let mut block = api::Block::new(&language, body);
                block.width = export::WIDTH;
                let Some(context) = community.context(&plugin, Some(note), &light, cx) else {
                    return scriba_shell::workspace::blocks::unavailable();
                };
                let message = api::Message::Block(block);
                let answer = community.call(&plugin, message, context, |reply| reply, cx);
                BlockResult::Later(Box::new(move || export::result(&name, answer.block())))
            };
            (kept, Box::new(run) as BlockExporter<'a>)
        };
        self.languages.iter().map(export).collect()
    }

    fn entity(&self) -> AnyEntity {
        self.blocks.clone().into_any()
    }
}
