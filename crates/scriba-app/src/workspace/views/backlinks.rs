//! Quem aponta para a nota em foco e, abaixo, os links do vault que não levam
//! a lugar nenhum.

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::{hint, row};
use crate::i18n::{t, tf};
use crate::workspace::Workspace;
use crate::workspace::index::VaultIndex;
use crate::workspace::linking::{Unresolved, unresolved_targets};
use crate::workspace::panels::{PanelContext, VaultModel};

/// Limite de linhas desenhadas: o painel não é virtualizado.
const LIMIT: usize = 200;

struct Mention {
    range: Range<usize>,
    context: SharedString,
}

pub(crate) struct Backlinks {
    workspace: WeakEntity<Workspace>,
    vault: Entity<VaultModel>,
    index: Entity<VaultIndex>,
    /// Por nota de origem.
    sources: Vec<(VaultPath, Vec<Mention>)>,
    unresolved: Vec<Unresolved>,
    show_unresolved: bool,
    _subscriptions: [Subscription; 2],
}

impl Backlinks {
    pub fn new(context: &PanelContext, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&context.vault, |this, _, cx| this.refresh(cx)),
            cx.observe(&context.index, |this, _, cx| this.refresh(cx)),
        ];
        let mut this = Self {
            workspace: context.workspace.clone(),
            vault: context.vault.clone(),
            index: context.index.clone(),
            sources: Vec::new(),
            unresolved: Vec::new(),
            show_unresolved: false,
            _subscriptions: subscriptions,
        };
        this.refresh(cx);
        this
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let active = self.vault.read(cx).active.clone();
        let data = self.index.read(cx).data();
        self.sources.clear();
        if let Some(active) = active {
            for reference in data.links.backlinks(&active) {
                let mention = Mention {
                    range: reference.link.range.clone(),
                    context: reference.link.context.trim().to_owned().into(),
                };
                match self.sources.last_mut() {
                    Some((source, mentions)) if source == reference.source => {
                        mentions.push(mention)
                    }
                    _ => self.sources.push((reference.source.clone(), vec![mention])),
                }
            }
        }
        self.unresolved = if self.show_unresolved {
            unresolved_targets(&data)
        } else {
            Vec::new()
        };
        drop(data);
        cx.notify();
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

fn link_row(
    id: usize,
    label: SharedString,
    path: VaultPath,
    range: Range<usize>,
    cx: &mut Context<Backlinks>,
) -> Stateful<Div> {
    row(("link", id), cx)
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .child(div().pl_3().line_clamp(3).child(label))
        .on_click(
            cx.listener(move |this, _, window, cx| this.open(&path, range.clone(), window, cx)),
        )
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
                    link_row(next, label, source.clone(), range.clone(), cx).into_any_element(),
                );
            }
        }

        let chevron = if self.show_unresolved {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let toggle = row("unresolved", cx)
            .h_flex()
            .gap_1()
            .child(Icon::new(chevron).small())
            // `min_w_0` deixa o título quebrar a linha no painel estreito.
            .child(div().min_w_0().child(t("backlinks.unresolved")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_unresolved = !this.show_unresolved;
                this.refresh(cx);
            }));
        let count = tf("backlinks.count", &[("count", &total.to_string())]);

        div()
            .id("backlinks")
            .v_flex()
            .size_full()
            .overflow_y_scroll()
            .px_1()
            .pb_3()
            .gap_0p5()
            .child(hint(count, cx).text_xs())
            .when(total == 0, |this| this.child(hint(t("backlinks.none"), cx)))
            .children(rows)
            .child(div().pt_2().child(toggle))
            .when(self.show_unresolved && unresolved.is_empty(), |this| {
                this.child(hint(t("backlinks.unresolved.none"), cx))
            })
            .children(unresolved)
    }
}
