//! Quem aponta para a nota em foco e, abaixo, os links do vault que não levam
//! a lugar nenhum.

mod status;

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::search::{fold_text, unlinked_mentions};
use scriba_core::vault::{ExcludedFolders, VaultPath};

use scriba_shell::app::zoomed;
use scriba_shell::commands::Command;
use scriba_shell::commands::shell::register_command_after;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::theme::metrics::*;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::file_kinds::file_kinds;
use scriba_shell::workspace::index::{IndexData, VaultIndex};
use scriba_shell::workspace::linking::{Unresolved, unresolved_targets};
use scriba_shell::workspace::panel_parts::{
    PreviewAt, command_button, empty_state, highlighted, label, row, with_preview,
};
use scriba_shell::workspace::panels::{
    PanelContext, Placement, VaultModel, ViewSpec, register_view,
};
use scriba_shell::workspace::status_items::register_note_status;
use scriba_shell::workspace::store::VaultStore;

pub(crate) fn register(cx: &mut Registrar) {
    register_view(
        cx,
        ViewSpec {
            id: "backlinks",
            title_key: "view.backlinks",
            icon: IconName::Link,
            placement: Placement::Right,
            rail: false,
            build: |context, _, cx| cx.new(|cx| Backlinks::new(context, cx)).into(),
        },
    );
    register_command_after(
        cx,
        "view.tags",
        Command::new("view.backlinks", "cmd.backlinks", &[], |w, window, cx| {
            w.open_view("backlinks", window, cx)
        }),
    );
    register_note_status(cx, status::ITEM);
}

/// Limite de linhas desenhadas: o painel não é virtualizado.
const LIMIT: usize = 200;

struct Mention {
    range: Range<usize>,
    /// O trecho citado; só as menções sem link o usam.
    text: String,
    context: SharedString,
    /// Onde o link está em `context`, para destacá-lo.
    mark: Option<Range<usize>>,
}

/// Onde `range` de `content` aparece no contexto `context`.
fn mark_in(content: Option<&str>, range: &Range<usize>, context: &str) -> Option<Range<usize>> {
    let raw = content?.get(range.clone())?;
    let at = context.find(raw)?;
    Some(at..at + raw.len())
}

pub struct Backlinks {
    workspace: WeakEntity<Workspace>,
    vault: Entity<VaultModel>,
    index: Entity<VaultIndex>,
    store: Entity<VaultStore>,
    /// Por nota de origem.
    sources: Vec<(VaultPath, Vec<Mention>)>,
    unresolved: Vec<Unresolved>,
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
                let context = reference.link.context.trim();
                let content = data.search.content(reference.source);
                let mention = Mention {
                    range: reference.link.range.clone(),
                    text: String::new(),
                    mark: mark_in(content, &reference.link.range, context),
                    context: context.to_owned().into(),
                };
                group(&mut self.sources, reference.source, mention);
            }
        }
        // Pelo nome, sem caixa nem acento: "Índice" antes de "Lançamento".
        self.sources
            .sort_by_cached_key(|(path, _)| (fold_text(path.stem()), path.clone()));
        self.refresh_mentions(&active, &data, cx);
        self.unresolved = unresolved_targets(&data);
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
                mark: None,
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
    mark: Option<Range<usize>>,
    path: VaultPath,
    range: Range<usize>,
    cx: &mut Context<Backlinks>,
) -> Stateful<Div> {
    let at = range.start;
    let hover = cx.theme().accent;
    let row = div()
        .id(("link", id))
        .debug_selector(move || format!("link-{id}"))
        .rounded(cx.theme().radius)
        .hover(move |style| style.bg(hover));
    with_preview(row, workspace, path.clone(), PreviewAt::Offset(at))
        .text_size(zoomed(cx, TEXT_SMALL))
        .line_height(relative(SNIPPET_LINE_HEIGHT))
        .text_color(cx.theme().secondary_foreground)
        .child(div().line_clamp(3).text_ellipsis().child(highlighted(
            label.into(),
            mark.as_slice(),
            cx,
        )))
        .on_click(
            cx.listener(move |this, _, window, cx| this.open(&path, range.clone(), window, cx)),
        )
}

/// A nota de origem: ícone, nome e pasta ("raiz" no topo do vault).
fn source_title(id: usize, source: &VaultPath, cx: &App) -> Stateful<Div> {
    let muted = cx.theme().muted_foreground;
    let folder = source
        .parent()
        .map_or_else(|| t("backlinks.root"), |folder| folder.to_string().into());
    div()
        .id(("source", id))
        .h_flex()
        .gap(zoomed(cx, TREE_ICON_GAP))
        .child(
            Icon::new(IconName::FileText)
                .size(zoomed(cx, 14.))
                .text_color(muted),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .font_semibold()
                .child(SharedString::from(
                    file_kinds(cx).display_name(source).to_owned(),
                )),
        )
        .child(
            div()
                .flex_none()
                .text_caption()
                .text_color(muted)
                .child(folder),
        )
}

/// O cartão de uma nota de origem, com os trechos que citam a nota em foco.
fn source_card(cx: &App) -> Div {
    let hover = cx.theme().accent;
    div()
        .v_flex()
        .px(zoomed(cx, SPACE_3))
        .py(zoomed(cx, SPACE_2P5))
        .gap(zoomed(cx, SPACE_1))
        .rounded(cx.theme().radius)
        .hover(move |style| style.bg(hover))
}

/// Rótulo de seção, na folga do canvas.
fn section(text: SharedString, cx: &App) -> Div {
    label(text, cx)
        .pt(zoomed(cx, SPACE_1P5))
        .px(zoomed(cx, SPACE_3))
        .pb(zoomed(cx, SPACE_0P5))
}

/// Texto solto de uma seção ("Todos os links têm destino.").
fn note(text: SharedString, cx: &App) -> Div {
    div()
        .px(zoomed(cx, SPACE_3))
        .py(zoomed(cx, SPACE_1))
        .text_size(zoomed(cx, TEXT_SMALL))
        .text_color(cx.theme().secondary_foreground)
        .child(text)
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
                    .child(SharedString::from(
                        file_kinds(cx).display_name(source).to_owned(),
                    ))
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
                            mark: None,
                        };
                        this.link(&path, &mention, window, cx)
                    }));
                let row = link_row(
                    self.workspace.clone(),
                    *next,
                    context,
                    None,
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

/// Cabeçalho recolhível de uma seção, como rótulo.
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
    let muted = cx.theme().muted_foreground;
    div()
        .id(id)
        .h_flex()
        .gap(zoomed(cx, SPACE_1))
        .pt(zoomed(cx, SPACE_1P5))
        .px(zoomed(cx, SPACE_3))
        .pb(zoomed(cx, SPACE_0P5))
        .text_caption()
        .line_height(relative(CANVAS_LINE_HEIGHT))
        .text_color(muted)
        .debug_selector(move || format!("{id}-toggle"))
        // `min_w_0` deixa o título quebrar a linha no painel estreito.
        .child(div().min_w_0().child(t(title)))
        .child(Icon::new(chevron).size(zoomed(cx, 12.)).text_color(muted))
}

impl Render for Backlinks {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let total: usize = self
            .sources
            .iter()
            .map(|(_, mentions)| mentions.len())
            .sum();
        let mut next = 0;
        let mut cards: Vec<AnyElement> = Vec::new();
        for (source, mentions) in &self.sources {
            if next >= LIMIT {
                break;
            }
            next += 1;
            let (path, first) = (source.clone(), mentions[0].range.clone());
            let title =
                source_title(next, source, cx).on_click(cx.listener(move |this, _, window, cx| {
                    this.open(&path, first.clone(), window, cx)
                }));
            let mut card = source_card(cx).child(title);
            for mention in mentions.iter().take(LIMIT - next) {
                next += 1;
                card = card.child(link_row(
                    self.workspace.clone(),
                    next,
                    mention.context.clone(),
                    mention.mark.clone(),
                    source.clone(),
                    mention.range.clone(),
                    cx,
                ));
            }
            cards.push(card.into_any_element());
        }

        let mut unresolved: Vec<AnyElement> = Vec::new();
        for (target, uses) in self.unresolved.iter().take(LIMIT) {
            next += 1;
            unresolved.push(
                note(format!("{target} ({})", uses.len()).into(), cx)
                    .text_color(cx.theme().foreground)
                    .into_any_element(),
            );
            for (source, range) in uses.iter().take(5) {
                next += 1;
                let label = SharedString::from(file_kinds(cx).display_name(source).to_owned());
                unresolved.push(
                    link_row(
                        self.workspace.clone(),
                        next,
                        label,
                        None,
                        source.clone(),
                        range.clone(),
                        cx,
                    )
                    .px(zoomed(cx, SPACE_3))
                    .into_any_element(),
                );
            }
        }

        let mentions_toggle = toggle_row("mentions", "backlinks.mentions", self.show_mentions, cx)
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_mentions = !this.show_mentions;
                this.mentions_limit = LIMIT;
                this.refresh(cx);
            }));
        let mention_rows = self.mention_rows(&mut next, cx);
        let count = tf("backlinks.count", &[("count", &total.to_string())]);
        let divider = || {
            div()
                .h_px()
                .flex_none()
                .mx(zoomed(cx, SPACE_1P5))
                .my(zoomed(cx, SPACE_2))
                .bg(cx.theme().border)
        };

        div()
            .id("backlinks")
            .v_flex()
            .size_full()
            .overflow_y_scroll()
            .p(zoomed(cx, SPACE_1P5))
            .gap(zoomed(cx, SPACE_0P5))
            .text_size(zoomed(cx, TEXT_BODY))
            .line_height(relative(CANVAS_LINE_HEIGHT))
            .child(section(count, cx))
            .when(total == 0, |this| {
                this.child(empty_state(
                    IconName::Link,
                    t("backlinks.empty.title"),
                    t("backlinks.empty.text"),
                    Some(
                        command_button(
                            "backlinks-empty-open",
                            "note.quick_open",
                            "cmd.quick_open",
                            &self.workspace,
                            cx,
                        )
                        .into_any_element(),
                    ),
                    cx,
                ))
            })
            .children(cards)
            .child(divider())
            .child(mentions_toggle)
            .when(self.show_mentions && self.mentions.is_empty(), |this| {
                this.child(note(t("backlinks.mentions.none"), cx))
            })
            .children(mention_rows)
            .child(divider())
            .child(section(t("backlinks.unresolved"), cx))
            .when(unresolved.is_empty(), |this| {
                this.child(note(t("backlinks.unresolved.none"), cx))
            })
            .children(unresolved)
    }
}
