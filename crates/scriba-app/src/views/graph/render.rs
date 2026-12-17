//! O desenho da vista: barra, área do grafo e rodapé.

use super::*;

impl Render for GraphView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.prepare(window, cx);
        let view = cx.entity().downgrade();
        let empty = self.empty_message(cx);
        let clear = (empty.is_some() && self.has_filter(cx)).then(|| {
            Button::new("graph-clear-filters")
                .debug_selector(|| "graph-clear-filters".into())
                .outline()
                .xsmall()
                .label(t("graph.clear_filters"))
                .on_click(cx.listener(|this, _, window, cx| this.clear_filters(window, cx)))
        });
        let muted = cx.theme().muted_foreground;
        let on_node = self.hover.is_some() || matches!(self.drag, Some(Drag::Node { .. }));
        v_flex()
            .size_full()
            // Um clique fora dos campos e botões devolve o foco ao grafo.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    if !window.default_prevented() {
                        this.focus.focus(window, cx);
                        window.prevent_default();
                    }
                }),
            )
            .key_context(VIEW_CONTEXT)
            .on_action(cx.listener(|this, _: &FocusGraph, window, cx| this.focus.focus(window, cx)))
            .child(self.toolbar(cx))
            .child(
                div()
                    .debug_selector(|| "graph-area".into())
                    .id("graph-area")
                    .on_hover(cx.listener(|this, hovered: &bool, _, cx| {
                        if !*hovered {
                            this.leave_area(cx);
                        }
                    }))
                    // Os atalhos de uma tecla valem só com o foco aqui: um
                    // contexto na raiz também tomaria as teclas dos campos.
                    .key_context(KEY_CONTEXT)
                    .track_focus(&self.focus)
                    .on_action(cx.listener(|this, _: &ZoomIn, _, cx| this.zoom(1.25, None, cx)))
                    .on_action(cx.listener(|this, _: &ZoomOut, _, cx| this.zoom(0.8, None, cx)))
                    .on_action(cx.listener(|this, _: &Fit, _, cx| this.refilter(cx)))
                    .on_action(cx.listener(|this, _: &PanLeft, _, cx| this.pan([PAN_STEP, 0.], cx)))
                    .on_action(
                        cx.listener(|this, _: &PanRight, _, cx| this.pan([-PAN_STEP, 0.], cx)),
                    )
                    .on_action(cx.listener(|this, _: &PanUp, _, cx| this.pan([0., PAN_STEP], cx)))
                    .on_action(
                        cx.listener(|this, _: &PanDown, _, cx| this.pan([0., -PAN_STEP], cx)),
                    )
                    .on_action(cx.listener(|this, _: &ToggleLocal, _, cx| {
                        this.set_local(!this.local, this.hops, cx)
                    }))
                    .on_action(cx.listener(|this, _: &Release, _, cx| this.release_all(cx)))
                    .on_action(
                        cx.listener(|this, _: &ShowNotes, _, cx| this.set_mode(Mode::Notes, cx)),
                    )
                    .on_action(
                        cx.listener(|this, _: &ShowTasks, _, cx| this.set_mode(Mode::Tasks, cx)),
                    )
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .when(on_node, |area| area.cursor_pointer())
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                    .on_mouse_down(MouseButton::Right, cx.listener(Self::mouse_down))
                    .on_mouse_move(cx.listener(|this, event, _, cx| this.mouse_move(event, cx)))
                    .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.abandon_drag(cx)),
                    )
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                        let delta = event.delta.pixel_delta(px(20.));
                        let factor = (f32::from(delta.y) * 0.004).exp();
                        let at = this.local_point(event.position);
                        this.zoom(factor, Some(at), cx);
                    }))
                    .child(self.canvas(cx))
                    .children(self.display_panel(cx))
                    .children(self.fixed_legend(cx))
                    .child(self.zoom_corner(cx))
                    .children(empty.map(|message| {
                        v_flex()
                            .absolute()
                            .inset_0()
                            .gap_2()
                            .items_center()
                            .justify_center()
                            .text_color(muted)
                            .child(message)
                            .children(clear)
                    }))
                    // Por último: o resto da área tem de ser montado antes.
                    .context_menu(move |menu, _, cx| match view.upgrade() {
                        Some(view) => view.read(cx).context_menu(menu, &view),
                        None => menu,
                    }),
            )
            .child(self.footer(cx))
    }
}
