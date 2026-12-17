//! Quem aponta para a nota em foco e, abaixo, os links do vault que não levam
//! a lugar nenhum.

use crate::theme::metrics::TextCaption as _;
use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::search::unlinked_mentions;
use scriba_core::vault::{ExcludedFolders, VaultPath};

use super::{PreviewAt, command_button, empty_state, hint, row, with_preview};
use crate::i18n::{t, tf};
use crate::workspace::Workspace;
use crate::workspace::index::{IndexData, VaultIndex};
use crate::workspace::linking::{Unresolved, unresolved_targets};
use crate::workspace::panels::{PanelContext, VaultModel};
use crate::workspace::store::VaultStore;

/// Limite de linhas desenhadas: o painel não é virtualizado.
const LIMIT: usize = 200;

struct Mention {
    range: Range<usize>,
    /// O trecho citado; só as menções sem link o usam.
    text: String,
    context: SharedString,
}

pub(crate) struct Backlinks {
    workspace: WeakEntity<Workspace>,
    vault: Entity<VaultModel>,
    index: Entity<VaultIndex>,
    store: Entity<VaultStore>,
    /// Por nota de origem.
    sources: Vec<(VaultPath, Vec<Mention>)>,
    unresolved: Vec<Unresolved>,
    show_unresolved: bool,
    /// Menções sem link, só calculadas com a seção aberta.
    mentions: Vec<(VaultPath, Vec<Mention>)>,
    show_mentions: bool,
    mentions_limit: usize,
    mentions_more: bool,
    _subscriptions: [Subscription; 3],
}

impl Backlinks {
    pub fn new(context: &PanelContext, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&context.vault, |this, _, cx| this.refresh(cx)),
            cx.observe(&context.index, |this, _, cx| this.refresh(cx)),
            cx.observe(&context.store, |this, _, cx| this.refresh(cx)),
        ];
        let mut this = Self {
            workspace: context.workspace.clone(),
            vault: context.vault.clone(),
            index: context.index.clone(),
            store: context.store.clone(),
            sources: Vec::new(),
            unresolved: Vec::new(),
            show_unresolved: false,
            mentions: Vec::new(),
            show_mentions: false,
            mentions_limit: LIMIT,
            mentions_more: false,
            _subscriptions: subscriptions,
        };
        this.refresh(cx);
        this
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let active = self.vault.read(cx).active.clone();
        let data = self.index.read(cx).data();
        self.sources.clear();
        if let Some(active) = &active {
            for reference in data.links.backlinks(active) {
                let mention = Mention {
                    range: reference.link.range.clone(),
                    text: String::new(),
                    context: reference.link.context.trim().to_owned().into(),
                };
                group(&mut self.sources, reference.source, mention);
            }
        }
        self.refresh_mentions(&active, &data, cx);
        self.unresolved = if self.show_unresolved {
            unresolved_targets(&data)
        } else {
            Vec::new()
        };
        drop(data);
        cx.notify();
    }

    fn refresh_mentions(&mut self, active: &Option<VaultPath>, data: &IndexData, cx: &App) {
        self.mentions.clear();
        self.mentions_more = false;
        let Some(active) = active.as_ref().filter(|_| self.show_mentions) else {
            return;
        };
        let excluded = ExcludedFolders::new(&self.store.read(cx).config().excluded_folders);
        let found = unlinked_mentions(
            &data.search,
            &data.links,
            active,
            |path| !excluded.contains(path),
            self.mentions_limit,
        );
        self.mentions_more = found.more;
        for mention in found.found {
            let context = mention.context.trim().to_owned().into();
            let (range, text) = (mention.range, mention.text);
            let found = Mention {
                range,
                text,
                context,
            };
            group(&mut self.mentions, &mention.path, found);
        }
    }

    /// Quantas menções sem link foram calculadas (0 com a seção fechada).
    pub fn mention_count(&self) -> usize {
        self.mentions.iter().map(|(_, found)| found.len()).sum()
    }

    fn link(
        &mut self,
        source: &VaultPath,
        mention: &Mention,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(target) = self.vault.read(cx).active.clone() else {
            return;
        };
        let (range, text) = (mention.range.clone(), mention.text.clone());
        self.workspace
            .update(cx, |workspace, cx| {
                workspace.link_mention(source, range, &text, &target, window, cx)
            })
            .ok();
    }

    fn open(
        &mut self,
        path: &VaultPath,
        range: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.workspace
            .update(cx, |workspace, cx| {
                workspace.open_at(path, Some(range), window, cx)
            })
            .ok();
    }
}

/// Junta `mention` às anteriores da mesma nota de origem.
fn group(sources: &mut Vec<(VaultPath, Vec<Mention>)>, source: &VaultPath, mention: Mention) {
    match sources.last_mut() {
        Some((last, found)) if last == source => found.push(mention),
        _ => sources.push((source.clone(), vec![mention])),
    }
}

fn link_row(
    workspace: WeakEntity<Workspace>,
    id: usize,
    label: SharedString,
    path: VaultPath,
    range: Range<usize>,
    cx: &mut Context<Backlinks>,
) -> Stateful<Div> {
    let at = range.start;
    let row = row(("link", id), cx).debug_selector(move || format!("link-{id}"));
    with_preview(row, workspace, path.clone(), PreviewAt::Offset(at))
        .text_caption()
        .text_color(cx.theme().muted_foreground)
        .child(div().pl_3().line_clamp(3).child(label))
        .on_click(
            cx.listener(move |this, _, window, cx| this.open(&path, range.clone(), window, cx)),
        )
}

impl Backlinks {
    /// Linhas das menções sem link e, se houver mais, a de "Mostrar mais".
    fn mention_rows(&self, next: &mut usize, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        for (index, (source, found)) in self.mentions.iter().enumerate() {
            *next += 1;
            let (path, first) = (source.clone(), found[0].range.clone());
            rows.push(
                row(("source", *next), cx)
                    .font_semibold()
                    .debug_selector(move || format!("mention-source-{index}"))
                    .child(SharedString::from(source.stem().to_owned()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open(&path, first.clone(), window, cx)
                    }))
                    .into_any_element(),
            );
            for mention in found {
                *next += 1;
                let (context, range) = (mention.context.clone(), mention.range.clone());
                let (path, found) = (
                    source.clone(),
                    (mention.range.clone(), mention.text.clone()),
                );
                let button = Button::new(("mention-link", *next))
                    .ghost()
                    .xsmall()
                    .label(t("backlinks.mentions.link"))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        cx.stop_propagation();
                        let mention = Mention {
                            range: found.0.clone(),
                            text: found.1.clone(),
                            context: SharedString::default(),
                        };
                        this.link(&path, &mention, window, cx)
                    }));
                let row = link_row(
                    self.workspace.clone(),
                    *next,
                    context,
                    source.clone(),
                    range,
                    cx,
                );
                let marked = div().debug_selector(move || format!("mention-link-{index}"));
                rows.push(
                    row.h_flex()
                        .gap_1()
                        .child(marked.child(button))
                        .into_any_element(),
                );
            }
        }
        if self.mentions_more {
            rows.push(
                row("mentions-more", cx)
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(t("backlinks.mentions.more"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.mentions_limit += LIMIT;
                        this.refresh(cx);
                    }))
                    .into_any_element(),
            );
        }
        rows
    }
}

/// Cabeçalho recolhível de uma seção.
fn toggle_row(
    id: &'static str,
    title: &'static str,
    open: bool,
    cx: &mut Context<Backlinks>,
) -> Stateful<Div> {
    let chevron = if open {
        IconName::ChevronDown
    } else {
        IconName::ChevronRight
    };
    row(id, cx)
        .h_flex()
        .gap_1()
        .debug_selector(move || format!("{id}-toggle"))
        .child(Icon::new(chevron).small())
        // `min_w_0` deixa o título quebrar a linha no painel estreito.
        .child(div().min_w_0().child(t(title)))
}

impl Render for Backlinks {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let total: usize = self
            .sources
            .iter()
            .map(|(_, mentions)| mentions.len())
            .sum();
        let mut next = 0;
        let mut rows: Vec<AnyElement> = Vec::new();
        for (source, mentions) in &self.sources {
            if next >= LIMIT {
                break;
            }
            next += 1;
            let (path, first) = (source.clone(), mentions[0].range.clone());
            rows.push(
                row(("source", next), cx)
                    .font_semibold()
                    .child(SharedString::from(source.stem().to_owned()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.open(&path, first.clone(), window, cx)
                    }))
                    .into_any_element(),
            );
            for mention in mentions.iter().take(LIMIT - next) {
                next += 1;
                rows.push(
                    link_row(
                        self.workspace.clone(),
                        next,
                        mention.context.clone(),
                        source.clone(),
                        mention.range.clone(),
                        cx,
                    )
                    .into_any_element(),
                );
            }
        }

        let mut unresolved: Vec<AnyElement> = Vec::new();
        for (target, uses) in self.unresolved.iter().take(LIMIT) {
            next += 1;
            unresolved.push(
                div()
                    .px_2()
                    .py_0p5()
                    .child(SharedString::from(format!("{target} ({})", uses.len())))
                    .into_any_element(),
            );
            for (source, range) in uses.iter().take(5) {
                next += 1;
                let label = SharedString::from(source.stem().to_owned());
                unresolved.push(
                    link_row(
                        self.workspace.clone(),
                        next,
                        label,
                        source.clone(),
                        range.clone(),
                        cx,
                    )
                    .into_any_element(),
                );
            }
        }

        let toggle = toggle_row(
            "unresolved",
            "backlinks.unresolved",
            self.show_unresolved,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.show_unresolved = !this.show_unresolved;
            this.refresh(cx);
        }));
        let mentions_toggle = toggle_row("mentions", "backlinks.mentions", self.show_mentions, cx)
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_mentions = !this.show_mentions;
                this.mentions_limit = LIMIT;
                this.refresh(cx);
            }));
        let mention_rows = self.mention_rows(&mut next, cx);
        let count = tf("backlinks.count", &[("count", &total.to_string())]);

        div()
            .id("backlinks")
            .v_flex()
            .size_full()
            .overflow_y_scroll()
            .px_1()
            .pb_3()
            .gap_0p5()
            .child(hint(count, cx).text_caption())
            .when(total == 0, |this| {
                this.child(empty_state(
                    IconName::Link,
                    t("backlinks.empty.title"),
                    t("backlinks.empty.text"),
                    Some(command_button(
                        "backlinks-empty-open",
                        "note.quick_open",
                        "cmd.quick_open",
                        &self.workspace,
                        cx,
                    )),
                    cx,
                ))
            })
            .children(rows)
            .child(div().pt_2().child(mentions_toggle))
            .when(self.show_mentions && self.mentions.is_empty(), |this| {
                this.child(hint(t("backlinks.mentions.none"), cx))
            })
            .children(mention_rows)
            .child(div().pt_2().child(toggle))
            .when(self.show_unresolved && unresolved.is_empty(), |this| {
                this.child(hint(t("backlinks.unresolved.none"), cx))
            })
            .children(unresolved)
    }
}
