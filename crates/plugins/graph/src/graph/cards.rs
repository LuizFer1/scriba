//! Por cima do desenho: os cartões das tarefas, o "Espera por" da tarefa
//! bloqueada sob o ponteiro e a dica da nota sob o ponteiro.

use super::*;
use scriba_plugin_tasks::edit::{TaskChange, edit_task};
use scriba_shell::app::zoomed;
use scriba_shell::theme::metrics::{
    GRAPH_CARD, GRAPH_CARD_CHECK, GRAPH_CARD_PADDING, GRAPH_CARD_TEXT, GRAPH_LABEL_LINE,
    GRAPH_TOOLTIP, GRAPH_WAITING_GAP, RADIUS_LG, RADIUS_MD, SPACE_2P5, SPACE_3, TEXT_BODY,
    TEXT_CAPTION, TEXT_SMALL,
};
use scriba_shell::ui::check::check_box;

/// Abaixo desta largura o cartão é só a caixa, sem texto.
const MIN_TEXT_WIDTH: f32 = 60.;

impl GraphView {
    /// O cartão de `node` na área: canto e tamanho, em pixels.
    fn card_frame(&self, node: usize) -> Option<([f32; 2], [f32; 2])> {
        let center = self
            .camera
            .to_screen(*self.positions.get(node)?, self.size());
        let [width, height] = GRAPH_CARD.map(|side| side * self.camera.zoom);
        Some((
            [center[0] - width / 2., center[1] - height / 2.],
            [width, height],
        ))
    }

    /// Se `at` cai na caixa de marcar do cartão de `node`.
    pub(super) fn on_check(&self, node: usize, at: [f32; 2]) -> bool {
        let Some(([left, top], [_, height])) = self.card_frame(node) else {
            return false;
        };
        let zoom = self.camera.zoom;
        let start = left + GRAPH_CARD_PADDING * zoom;
        let middle = top + height / 2.;
        let reach = GRAPH_CARD_CHECK * zoom / 2. + 4.;
        self.data.is_card(node)
            && (start - 4.0..=start + GRAPH_CARD_CHECK * zoom + 4.).contains(&at[0])
            && (at[1] - middle).abs() <= reach
    }

    /// Marca ou desmarca a tarefa do cartão.
    pub(super) fn toggle(&mut self, node: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(key) = self.task_key(node) else {
            return;
        };
        let result = self.workspace.update(cx, |workspace, cx| {
            edit_task(workspace, &key, &TaskChange::Toggle, window, cx)
        });
        if let Ok(Err(error)) = result {
            self.report(&error, cx);
        }
    }

    pub(super) fn cards(&self, cx: &App) -> Vec<AnyElement> {
        let theme = cx.theme();
        let size = self.size();
        let zoom = self.camera.zoom;
        let target = self.preview;
        (0..self.data.nodes.len())
            .filter_map(|node| {
                let info = &self.data.nodes[node];
                let NodeKind::Task {
                    done,
                    blocked,
                    cycle,
                } = info.kind
                else {
                    return None;
                };
                let ([left, top], [width, height]) = self.card_frame(node)?;
                if left > size[0] || top > size[1] || left + width < 0. || top + height < 0. {
                    return None;
                }
                let hovered = self.hover == Some(node);
                let edge = match target.filter(|(over, _)| *over == node) {
                    Some((_, LinkPreview::Valid)) => theme.ring,
                    Some((_, LinkPreview::Cycle)) => theme.danger,
                    _ if cycle => theme.danger,
                    _ if hovered => theme.secondary_foreground,
                    _ => theme.input,
                };
                let mark = if cycle {
                    Some((IconName::RefreshCw, theme.danger))
                } else if blocked && !done {
                    Some((IconName::Lock, theme.warning))
                } else {
                    None
                };
                let scaled = |value: f32| px(value * zoom);
                let card = div()
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(width))
                    .h(px(height))
                    .flex()
                    .items_center()
                    .gap(scaled(SPACE_2P5))
                    .px(scaled(GRAPH_CARD_PADDING))
                    .rounded(scaled(RADIUS_LG))
                    .border_1()
                    .border_color(edge)
                    .bg(if hovered { theme.accent } else { theme.popover })
                    .when(info.faded, |card| card.opacity(0.4))
                    .text_size(scaled(GRAPH_CARD_TEXT))
                    .child(check_box(GRAPH_CARD_CHECK * zoom, done, false, cx));
                let card = if width < MIN_TEXT_WIDTH {
                    card
                } else {
                    card.child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(done, |title| {
                                title.text_color(theme.muted_foreground).line_through()
                            })
                            .child(info.label.clone()),
                    )
                    .children(mark.map(|(icon, color)| {
                        Icon::new(icon)
                            .size(scaled(GRAPH_CARD_TEXT))
                            .text_color(color)
                    }))
                };
                Some(card.into_any_element())
            })
            .collect()
    }

    /// "Espera por: …" sobre a tarefa bloqueada sob o ponteiro: o que ainda
    /// falta fazer antes dela.
    pub(super) fn waiting(&self, cx: &App) -> Option<AnyElement> {
        let node = self.hover?;
        let NodeKind::Task {
            blocked: true,
            done: false,
            ..
        } = self.data.nodes.get(node)?.kind
        else {
            return None;
        };
        let before: Vec<&str> = self
            .data
            .edges
            .iter()
            .filter(|edge| edge.style == EdgeStyle::Depends && edge.from as usize == node)
            .filter_map(|edge| self.data.nodes.get(edge.to as usize))
            .filter(|other| !matches!(other.kind, NodeKind::Task { done: true, .. }))
            .map(|other| other.label.as_str())
            .collect();
        if before.is_empty() {
            return None;
        }
        let ([left, top], _) = self.card_frame(node)?;
        let zoom = self.camera.zoom;
        Some(
            div()
                .debug_selector(|| "graph-waiting".into())
                .absolute()
                .left(px(left))
                .top(px(top - GRAPH_WAITING_GAP * zoom))
                .text_size(px(TEXT_SMALL * zoom))
                .text_color(cx.theme().muted_foreground)
                .whitespace_nowrap()
                .child(tf("graph.waiting", &[("tasks", &before.join(", "))]))
                .into_any_element(),
        )
    }

    /// A dica da nota sob o ponteiro: pasta, ligações e links sem destino.
    pub(super) fn tooltip(&self, cx: &App) -> Option<AnyElement> {
        if self.drag.is_some() {
            return None;
        }
        let node = self.hover?;
        let NodeSource::Note(path) = &self.data.nodes.get(node)?.source else {
            return None;
        };
        let ghosts = {
            let index = self.index.read(cx);
            let data = index.data();
            data.links
                .outgoing(path)
                .iter()
                .filter(|link| link.resolved.is_none())
                .count()
        };
        let folder = path
            .as_str()
            .rsplit_once('/')
            .map(|(folder, _)| folder.rsplit('/').next().unwrap_or(folder).to_owned());
        let details: Vec<SharedString> = folder
            .map(SharedString::from)
            .into_iter()
            .chain([tn("graph.tooltip.links", self.data.degree(node))])
            .chain((ghosts > 0).then(|| tn("graph.tooltip.ghosts", ghosts)))
            .collect();
        let theme = cx.theme();
        let center = self.camera.to_screen(self.positions[node], self.size());
        let gap = self.data.radius(node) * self.camera.zoom + 4.;
        let size = self.size();
        // Sem espaço acima do nó, a dica desce para baixo dele e do rótulo.
        let above = center[1] - gap > f32::from(zoomed(cx, GRAPH_TOOLTIP));
        Some(
            v_flex()
                .debug_selector(|| "graph-tooltip".into())
                .absolute()
                .right(px(size[0] - center[0] - gap))
                .map(|tip| match above {
                    true => tip.bottom(px(size[1] - center[1] + gap)),
                    false => tip.top(px(center[1] + gap + GRAPH_LABEL_LINE)),
                })
                .px(zoomed(cx, SPACE_3))
                .py(zoomed(cx, SPACE_2P5))
                .gap(px(2.))
                .rounded(px(RADIUS_MD))
                .border_1()
                .border_color(theme.input)
                .bg(theme.popover)
                .shadow_lg()
                .child(
                    div()
                        .text_size(zoomed(cx, TEXT_BODY))
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(self.data.nodes[node].label.clone()),
                )
                .child(
                    div()
                        .text_size(zoomed(cx, TEXT_CAPTION))
                        .text_color(theme.muted_foreground)
                        .whitespace_nowrap()
                        .child(SharedString::from(
                            details
                                .iter()
                                .map(AsRef::as_ref)
                                .collect::<Vec<&str>>()
                                .join(" · "),
                        )),
                )
                .into_any_element(),
        )
    }
}
