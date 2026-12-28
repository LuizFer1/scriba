//! Para onde a nota em foco aponta: links resolvidos, links sem destino (com
//! "Criar") e notas citadas pelo nome sem link (com "Vincular").

use std::ops::Range;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::links::LinkKind;
use scriba_core::search::mentioned_notes;
use scriba_core::vault::{ExcludedFolders, VaultPath};

use scriba_shell::commands::Command;
use scriba_shell::commands::shell::register_command_after;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::file_kinds::file_kinds;
use scriba_shell::workspace::index::VaultIndex;
use scriba_shell::workspace::panel_parts::{
    PreviewAt, command_button, empty_state, header, hint, row, with_preview,
};
use scriba_shell::workspace::panels::{
    PanelContext, Placement, VaultModel, ViewSpec, register_view,
};
use scriba_shell::workspace::store::VaultStore;

pub(crate) fn register(cx: &mut Registrar) {
    register_view(
        cx,
        ViewSpec {
            id: "outgoing",
            title_key: "view.outgoing",
            icon: IconName::Link,
            placement: Placement::Right,
            rail: false,
            build: |context, _, cx| cx.new(|cx| Outgoing::new(context, cx)).into(),
        },
    );
    register_command_after(
        cx,
        "view.backlinks",
        Command::new("view.outgoing", "cmd.outgoing", &[], |w, window, cx| {
            w.open_view("outgoing", window, cx)
        }),
    );
}

/// Limite de notas citadas: o painel não é virtualizado.
const LIMIT: usize = 200;

struct Missing {
    written: String,
    wiki: bool,
}

struct Cited {
    target: VaultPath,
    range: Range<usize>,
    text: String,
}

pub struct Outgoing {
    workspace: WeakEntity<Workspace>,
    vault: Entity<VaultModel>,
    index: Entity<VaultIndex>,
    store: Entity<VaultStore>,
    resolved: Vec<VaultPath>,
    missing: Vec<Missing>,
    /// Só calculadas com a seção aberta.
    cited: Vec<Cited>,
    show_cited: bool,
    ready: bool,
    _subscriptions: [Subscription; 3],
}

impl Outgoing {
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
            resolved: Vec::new(),
            missing: Vec::new(),
            cited: Vec::new(),
            show_cited: false,
            ready: false,
            _subscriptions: subscriptions,
        };
        this.refresh(cx);
        this
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let active = self.vault.read(cx).active.clone();
        self.ready = self.index.read(cx).is_ready();
        let data = self.index.read(cx).data();
        (self.resolved, self.missing, self.cited) = Default::default();
        if let Some(active) = &active {
            for out in data.links.outgoing(active) {
                match out.resolved {
                    Some(target) => self.resolved.push(target),
                    None => self.missing.push(Missing {
                        written: out.link.target.clone(),
                        wiki: out.link.kind == LinkKind::Wiki,
                    }),
                }
            }
        }
        if let Some(active) = active.as_ref().filter(|_| self.show_cited) {
            let excluded = ExcludedFolders::new(&self.store.read(cx).config().excluded_folders);
            let (found, _) = mentioned_notes(
                &data.search,
                &data.links,
                active,
                |path| !excluded.contains(path),
                LIMIT,
            );
            for (target, mentions) in found {
                for mention in mentions {
                    self.cited.push(Cited {
                        target: target.clone(),
                        range: mention.range,
                        text: mention.text,
                    });
                }
            }
        }
        drop(data);
        cx.notify();
    }

    /// Links resolvidos, sem destino e menções sem link (para os testes).
    pub fn counts(&self) -> (usize, usize, usize) {
        (self.resolved.len(), self.missing.len(), self.cited.len())
    }

    fn active(&self, cx: &App) -> Option<VaultPath> {
        self.vault.read(cx).active.clone()
    }

    fn open(&mut self, path: &VaultPath, window: &mut Window, cx: &mut Context<Self>) {
        let path = path.clone();
        self.workspace
            .update(cx, |workspace, cx| {
                workspace.open_at(&path, None, window, cx)
            })
            .ok();
    }

    fn create(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(source), Some(missing)) = (self.active(cx), self.missing.get(index)) else {
            return;
        };
        let (written, wiki) = (missing.written.clone(), missing.wiki);
        self.workspace
            .update(cx, |workspace, cx| {
                workspace.create_missing(&source, &written, wiki, window, cx)
            })
            .ok();
    }

    fn link(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(source), Some(cited)) = (self.active(cx), self.cited.get(index)) else {
            return;
        };
        let (range, text, target) = (
            cited.range.clone(),
            cited.text.clone(),
            cited.target.clone(),
        );
        self.workspace
            .update(cx, |workspace, cx| {
                workspace.link_mention(&source, range, &text, &target, window, cx)
            })
            .ok();
    }

    fn resolved_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        for (index, item) in self.resolved.iter().enumerate() {
            let path = item.clone();
            let line = row(("resolved", index), cx)
                .debug_selector(move || format!("resolved-{index}"))
                .child(SharedString::from(
                    file_kinds(cx).display_name(&path).to_owned(),
                ))
                .on_click(cx.listener({
                    let path = path.clone();
                    move |this, _, window, cx| this.open(&path, window, cx)
                }));
            let preview = with_preview(line, self.workspace.clone(), path, PreviewAt::Start);
            rows.push(preview.into_any_element());
        }
        rows
    }

    fn missing_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        for (index, item) in self.missing.iter().enumerate() {
            let button = Button::new(("create", index))
                .ghost()
                .xsmall()
                .label(t("outgoing.create"))
                .on_click(cx.listener(move |this, _, window, cx| this.create(index, window, cx)));
            let marked = div().debug_selector(move || format!("create-{index}"));
            let line = row(("missing", index), cx)
                .h_flex()
                .gap_1()
                .child(
                    div()
                        .flex_1()
                        .truncate()
                        .child(SharedString::from(item.written.clone())),
                )
                .child(marked.child(button));
            rows.push(line.into_any_element());
        }
        rows
    }

    fn cited_rows(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut rows = Vec::new();
        for (index, item) in self.cited.iter().enumerate() {
            let button = Button::new(("cited-link", index))
                .ghost()
                .xsmall()
                .label(t("outgoing.link"))
                .on_click(cx.listener(move |this, _, window, cx| this.link(index, window, cx)));
            let marked = div().debug_selector(move || format!("cited-link-{index}"));
            let kinds = file_kinds(cx);
            let target = kinds.display_name(&item.target);
            let label = format!("{} → {target}", item.text);
            let line = row(("cited", index), cx)
                .h_flex()
                .gap_1()
                .child(div().flex_1().truncate().child(SharedString::from(label)))
                .child(marked.child(button));
            rows.push(line.into_any_element());
        }
        rows
    }
}

fn count_header(key: &str, count: usize, cx: &App) -> Div {
    header(tf(key, &[("count", &count.to_string())]), cx)
}

impl Render for Outgoing {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = div()
            .id("outgoing")
            .v_flex()
            .size_full()
            .overflow_y_scroll()
            .px_1()
            .pb_3()
            .gap_0p5();
        if self.vault.read(cx).active.is_none() {
            return body.child(
                empty_state(
                    IconName::Link,
                    t("empty.title"),
                    t("outgoing.empty.text"),
                    Some(
                        command_button(
                            "outgoing-empty-open",
                            "note.quick_open",
                            "cmd.quick_open",
                            &self.workspace,
                            cx,
                        )
                        .into_any_element(),
                    ),
                    cx,
                )
                .debug_selector(|| "outgoing-empty".to_owned()),
            );
        }
        if !self.ready {
            return body.child(hint(t("outgoing.indexing"), cx));
        }
        let (resolved, missing, cited) = (
            self.resolved_rows(cx),
            self.missing_rows(cx),
            self.cited_rows(cx),
        );
        let chevron = if self.show_cited {
            IconName::ChevronDown
        } else {
            IconName::ChevronRight
        };
        let toggle = row("cited", cx)
            .h_flex()
            .gap_1()
            .debug_selector(|| "cited-toggle".to_owned())
            .child(Icon::new(chevron).small())
            .child(div().min_w_0().child(t("outgoing.cited")))
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_cited = !this.show_cited;
                this.refresh(cx);
            }));
        let nothing = self.resolved.is_empty() && self.missing.is_empty();
        body.child(count_header("outgoing.resolved", self.resolved.len(), cx))
            .when(nothing, |this| {
                this.child(empty_state(
                    IconName::Link,
                    t("outgoing.none.title"),
                    t("outgoing.none.text"),
                    None,
                    cx,
                ))
            })
            .children(resolved)
            .when(!self.missing.is_empty(), |this| {
                this.child(count_header("outgoing.missing", self.missing.len(), cx))
            })
            .children(missing)
            .child(div().pt_2().child(toggle))
            .when(self.show_cited && cited.is_empty(), |this| {
                this.child(hint(t("outgoing.cited.none"), cx))
            })
            .children(cited)
    }
}
