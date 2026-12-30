//! Os painéis laterais e as abas que os plugins da comunidade desenham.

use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_community::manifest::Place;
use scriba_plugin_api as api;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::theme::metrics::{SPACE_1, SPACE_2P5, SPACE_5, TEXT_BODY};
use scriba_shell::workspace::panel_parts::header;
use scriba_shell::workspace::panels::{PanelContext, Placement, view};

use crate::content::ContentView;
use crate::drawing::{Ask, Drawing, measure};
use crate::service::{PREFIX, community};

pub(crate) fn placement(place: Place) -> Placement {
    match place {
        Place::Left => Placement::Left,
        Place::Right => Placement::Right,
        Place::Tab => Placement::Tab,
    }
}

/// Constrói a vista de qualquer painel: [`PanelContext::view`] diz qual é.
pub(crate) fn build(context: &PanelContext, window: &mut Window, cx: &mut App) -> AnyView {
    cx.new(|cx| PanelView::new(context, window, cx)).into()
}

/// Um painel ou uma aba. Só pede o conteúdo enquanto aparece.
pub struct PanelView {
    /// O id da vista, que também é a chave do título.
    view: &'static str,
    plugin: String,
    /// O id dele no manifesto.
    panel: String,
    /// A largura do conteúdo, sem zoom; só se sabe depois do primeiro quadro.
    width: Option<f32>,
    drawing: Entity<Drawing>,
}

impl PanelView {
    fn new(context: &PanelContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let id = context.view.strip_prefix(PREFIX).unwrap_or_default();
        // Nem o id do plugin nem o do painel têm ponto.
        let (plugin, panel) = id.split_once('.').unwrap_or_default();
        let around = context.clone();
        let drawing = cx.new(|cx| Drawing::new(plugin, around, Some(TEXT_BODY), window, cx));
        cx.observe(&drawing, |_, _, cx| cx.notify()).detach();
        // A nota em foco e o texto das notas.
        cx.observe(&context.vault, |_, _, cx| cx.notify()).detach();
        cx.observe(&context.index, |_, _, cx| cx.notify()).detach();
        if let Some(community) = community(cx) {
            cx.observe(&community, |_, _, cx| cx.notify()).detach();
        }
        Self {
            view: context.view,
            plugin: plugin.to_owned(),
            panel: panel.to_owned(),
            width: None,
            drawing,
        }
    }

    /// O conteúdo atual. Para os testes.
    pub fn content(&self, cx: &App) -> Entity<ContentView> {
        self.drawing.read(cx).content().clone()
    }

    /// O aviso no lugar do conteúdo que falhou. Para os testes.
    pub fn problem(&self, cx: &App) -> Option<SharedString> {
        self.drawing.read(cx).problem()
    }

    /// O pedido que o painel faria agora; nada enquanto não se sabe a largura.
    fn wanted(&self, cx: &App) -> Option<Ask> {
        let mut panel = api::Panel::new(&self.panel);
        panel.width = self.width?;
        let community = community(cx)?;
        let community = community.read(cx);
        Some(Ask {
            source: api::Source::Panel(panel),
            context: community.context(&self.plugin, None, cx.theme(), cx)?,
            edits: community.notes_revision(&self.plugin, cx),
            refreshed: community.refreshed(&self.plugin),
        })
    }
}

impl Render for PanelView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ask = self.wanted(cx);
        let shown = self.drawing.update(cx, |drawing, cx| {
            if let Some(ask) = ask {
                drawing.follow(ask, window, cx);
            }
            drawing.shown(true, cx)
        });
        let this = cx.weak_entity();
        let measured = move |width: f32, cx: &mut App| {
            this.update(cx, |this, cx| {
                this.width = Some(width);
                cx.notify();
            })
            .ok();
        };
        // Uma aba já tem o título dela em cima.
        let tab = view(cx, self.view).is_some_and(|spec| spec.placement == Placement::Tab);
        let (around, top) = if tab {
            (SPACE_5, SPACE_5)
        } else {
            (SPACE_2P5, SPACE_1)
        };
        let content = div()
            .relative()
            .w_full()
            .child(measure(self.width, measured, cx))
            .children(shown);
        div()
            .debug_selector(|| "plugin-panel".to_owned())
            .v_flex()
            .size_full()
            .when(!tab, |this| this.child(header(t(self.view), cx)))
            .child(
                div()
                    .id("plugin-panel-body")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p(zoomed(cx, around))
                    .pt(zoomed(cx, top))
                    .text_size(zoomed(cx, TEXT_BODY))
                    .child(content),
            )
    }
}
