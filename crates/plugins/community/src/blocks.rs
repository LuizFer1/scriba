//! Os blocos de código que os plugins da comunidade desenham numa janela.

use std::collections::{BTreeMap, HashMap};

use gpui_kit::component::{ActiveTheme as _, Theme};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::blocks::BlockResult;
use scriba_core::vault::VaultPath;
use scriba_plugin_api as api;
use scriba_shell::app::zoomed;
use scriba_shell::editor::{CodeBlock, MarkdownEditor};
use scriba_shell::guests::keep;
use scriba_shell::plugins::Registrar;
use scriba_shell::theme;
use scriba_shell::theme::metrics::TEXT_BODY;
use scriba_shell::workspace::blocks::{
    BlockContext, BlockExporter, BlockHost, register_blocks, set_live_renderer,
};
use scriba_shell::workspace::panels::PanelContext;

use crate::content::ContentView;
use crate::drawing::{Ask, Drawing, measure};
use crate::export;
use crate::service::community;

/// Blocos guardados por janela, e os bytes que os desenhos deles ocupam. Os que
/// estão à vista não contam: ficam sempre.
const KEPT: usize = 64;
const KEPT_BYTES: usize = 128 * 1024 * 1024;

/// Onde um bloco está escrito.
#[derive(Clone, PartialEq)]
struct Place {
    tab: u64,
    /// A nota embutida de onde ele vem.
    origin: Option<VaultPath>,
    language: String,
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
    drawing: Entity<Drawing>,
}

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

impl Blocks {
    /// O conteúdo de cada bloco, na ordem em que apareceram. Para os testes.
    pub fn contents(&self, cx: &App) -> Vec<Entity<ContentView>> {
        let views = self
            .slots
            .iter()
            .map(|slot| slot.drawing.read(cx).content());
        views.cloned().collect()
    }

    /// O aviso de cada bloco que falhou. Para os testes.
    pub fn problems(&self, cx: &App) -> Vec<SharedString> {
        let slots = self.slots.iter();
        let problems = slots.filter_map(|slot| slot.drawing.read(cx).problem());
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
        let panel = self.panel.clone();
        let drawing = cx.new(|cx| Drawing::new(plugin, panel, None, window, cx));
        cx.observe(&drawing, |_, _, cx| cx.notify()).detach();
        self.slots.push(Slot {
            key,
            place,
            unit: 0,
            body: String::new(),
            plugin: plugin.to_owned(),
            seen: self.frame,
            width: None,
            drawing,
        });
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
            source: api::Source::Block(block),
            // Quem não lê a nota não tem por que se refazer com ela.
            edits: context.note.as_ref().map_or(0, |_| edits),
            refreshed: community.refreshed(&slot.plugin),
            context,
        })
    }

    fn measured(&mut self, key: u64, width: f32, cx: &mut Context<Self>) {
        if let Some(slot) = self.slots.iter_mut().find(|slot| slot.key == key)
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
            let bytes: usize = away().map(|slot| slot.bytes(cx)).sum();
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
        let Some(slot) = self.slots.get(ix) else {
            return Empty.into_any_element();
        };
        let ask = self.wanted(slot, cx);
        let shown = slot.drawing.update(cx, |drawing, cx| {
            if let Some(ask) = ask {
                drawing.follow(ask, window, cx);
            }
            drawing.shown(block.interactive, cx)
        });
        let (key, this) = (slot.key, cx.weak_entity());
        let measured = move |width: f32, cx: &mut App| {
            this.update(cx, |this, cx| this.measured(key, width, cx))
                .ok();
        };
        let (clicked, unit) = (editor.clone(), block.unit);
        div()
            .id(("plugin-block", key))
            .debug_selector(|| "plugin-block".to_owned())
            .relative()
            .w_full()
            .min_h(zoomed(cx, TEXT_BODY))
            .child(measure(slot.width, measured, cx))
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
    /// Os bytes que os desenhos dele ocupam.
    fn bytes(&self, cx: &App) -> usize {
        self.drawing.read(cx).content().read(cx).bytes()
    }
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
