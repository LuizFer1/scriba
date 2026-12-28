//! O que a aba mostra: o desenho com a grade, a barra de zoom e a tela de erro.
//! Roda desloca, Ctrl+roda dá zoom no ponteiro, Espaço ou o botão do meio
//! arrastam; o botão esquerdo é dos gestos.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::t;
use scriba_shell::theme::metrics::*;
use scriba_shell::workspace::chrome::icon_button;
use scriba_shell::workspace::panel_parts::action_button;

use super::toolbar::rule;
use super::{Board, Sheet, clipboard, dot_step, pictures};
use crate::edit::{Command, Event, Layering, Tool};
use crate::files;
use crate::scene::Error;

/// O contexto de teclado do quadro, onde valem os atalhos dele.
pub(crate) const KEY_CONTEXT: &str = "DrawBoard";

actions!(draw_board, [LinkElement]);

/// Um comando sobre a escolha.
#[derive(Clone, PartialEq, Default, Debug, gpui_kit::Action)]
#[action(namespace = draw_board, no_json)]
struct Arrange(Command);

/// Os atalhos fixos; os outros são comandos, em `commands.rs`.
fn arrange_keys() -> impl Iterator<Item = (&'static str, Command)> {
    use Command::{Delete, Layer, Redo, Undo};
    [
        ("ctrl-z", Undo),
        ("ctrl-y", Redo),
        ("ctrl-shift-z", Redo),
        ("backspace", Delete),
        // Com Shift, há sistemas que entregam o caractere. Fora do registro,
        // para o menu mostrar a tecla e não ele.
        ("ctrl-{", Layer(Layering::Back)),
        ("ctrl-}", Layer(Layering::Front)),
    ]
    .into_iter()
}

pub(crate) fn bind_keys(cx: &mut App) {
    let context = Some(KEY_CONTEXT);
    cx.bind_keys([KeyBinding::new("ctrl-k", LinkElement, context)]);
    clipboard::bind_keys(cx, context);
    cx.bind_keys(
        arrange_keys().map(|(keys, command)| KeyBinding::new(keys, Arrange(command), context)),
    );
}

impl Board {
    fn wheel(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        let delta = event.delta.pixel_delta(window.line_height());
        let [x, y] = [delta.x, delta.y].map(|side| f64::from(f32::from(side)));
        if event.modifiers.secondary(cx) {
            let zoom = self.camera.zoom * (y / 500.).exp();
            self.zoom_to(zoom, self.local(event.position), cx);
        } else {
            self.camera.pan_by([x, y]);
            cx.notify();
        }
    }

    fn press(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus.clone(), cx);
        // Um clique fora do campo grava o que há nele.
        self.commit_text(window, cx);
        let hand = self.tool() == Tool::Hand;
        if event.button == MouseButton::Middle || self.space || hand {
            self.dragging = Some(event.position);
            cx.notify();
        } else {
            self.grab(event, window, cx);
        }
    }

    fn moved(&mut self, event: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(last) = self.dragging else {
            return self.drag_elements(event, window, cx);
        };
        // O botão foi solto fora da janela.
        if event.pressed_button.is_none() {
            return self.release_drag(cx);
        }
        let delta = event.position - last;
        self.camera
            .pan_by([delta.x, delta.y].map(|side| f64::from(f32::from(side))));
        self.dragging = Some(event.position);
        cx.notify();
    }

    pub(super) fn release_drag(&mut self, cx: &mut Context<Self>) {
        if self.dragging.take().is_some() {
            cx.notify();
        }
    }

    /// O foco ou a janela saiu: o soltar de Espaço e do botão não chega mais.
    pub(super) fn let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.space = false;
        self.dragging = None;
        // Nesta ordem: soltar pode começar uma linha ponto a ponto, que o
        // `Finish` então encerra.
        self.gesture(Event::Up, Modifiers::default(), window, cx);
        self.gesture(Event::Finish, Modifiers::default(), window, cx);
        cx.notify();
    }

    fn hold_space(&mut self, held: bool, key: &str, cx: &mut Context<Self>) {
        if key == "space" && self.space != held {
            self.space = held;
            cx.notify();
        }
    }

    /// Os pontos da grade e as imagens, do fundo para a frente.
    fn paint(&self, window: &mut Window, cx: &App) {
        let Some(Ok(sheet)) = &self.sheet else {
            return;
        };
        if let Some(grid) = sheet.grid {
            self.paint_grid(grid, window, cx);
        }
        let area = self.bounds;
        for (image, covers) in pictures::shown(&sheet.layers, sheet.editor.hidden()) {
            let at = self.camera.to_screen(covers);
            let bounds = Bounds::new(
                area.origin + point(px(at.x as f32), px(at.y as f32)),
                size(px(at.width as f32), px(at.height as f32)),
            );
            if bounds.intersects(&area) {
                // A falha é da placa de vídeo: o próximo quadro tenta de novo.
                let _ =
                    window.paint_image(bounds, bounds, Corners::default(), image.clone(), 0, false);
            }
        }
        self.paint_selection(window, cx);
    }

    fn paint_grid(&self, grid: f64, window: &mut Window, cx: &App) {
        let step = dot_step(grid, self.camera.zoom);
        let area = self.bounds;
        let [start_x, start_y] = self.camera.pan.map(|pan| (pan as f32).rem_euclid(step));
        let color = cx.theme().input;
        let mut x = start_x;
        while x < f32::from(area.size.width) {
            let mut y = start_y;
            while y < f32::from(area.size.height) {
                let dot = Bounds::new(
                    area.origin + point(px(x), px(y)),
                    size(px(DRAW_GRID_DOT), px(DRAW_GRID_DOT)),
                );
                window.paint_quad(fill(dot, color));
                y += step;
            }
            x += step;
        }
    }

    fn surface(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let board = cx.entity();
        let painter = board.clone();
        canvas(
            move |bounds, window, cx| {
                let density = window.scale_factor();
                if board.update(cx, |board, cx| board.placed(bounds, density, cx)) {
                    let id = board.entity_id();
                    window.defer(cx, move |_, cx| cx.notify(id));
                }
            },
            move |_, _, window, cx| painter.read(cx).paint(window, cx),
        )
        .absolute()
        .size_full()
    }

    /// Desfazer (`back`) ou refazer, apagado quando não há passo.
    fn history_button(&self, back: bool, cx: &mut Context<Self>) -> Div {
        let (id, icon, name, command) = if back {
            ("draw-undo", IconName::Undo2, "draw.undo", Command::Undo)
        } else {
            ("draw-redo", IconName::Redo2, "draw.redo", Command::Redo)
        };
        let has = matches!(&self.sheet, Some(Ok(sheet)) if sheet.editor.has_step(back));
        let label = t(name);
        let off = cx.theme().input;
        let button = icon_button(id, icon, DRAW_BAR_BUTTON, DRAW_BAR_ICON, false, cx)
            .tooltip(label.clone())
            .accessibility_label(label)
            .when(!has, |this| this.disabled(true).text_color(off))
            .on_click(cx.listener(move |this, _, window, cx| {
                this.act(window, cx, |editor| editor.run(command));
                window.focus(&this.focus.clone(), cx);
            }));
        div().debug_selector(move || id.to_owned()).child(button)
    }

    /// Menos, o valor, mais, "Ver tudo", desfazer e refazer, no canto de baixo.
    fn zoom_bar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let button = |id: &'static str, icon, label: SharedString, cx: &App| {
            let button = icon_button(id, icon, DRAW_BAR_BUTTON, DRAW_BAR_ICON, false, cx)
                .tooltip(label.clone())
                .accessibility_label(label);
            (button, div().debug_selector(move || id.to_owned()))
        };
        let (less, less_box) = button("draw-zoom-out", IconName::Minus, t("draw.zoom.out"), cx);
        let (more, more_box) = button("draw-zoom-in", IconName::Plus, t("draw.zoom.in"), cx);
        let (all, all_box) = button("draw-zoom-fit", IconName::Maximize, t("draw.zoom.fit"), cx);
        let percent = format!("{:.0}%", self.camera.zoom * 100.);
        let value = Button::new("draw-zoom-reset")
            .ghost()
            .h(zoomed(cx, DRAW_BAR_BUTTON))
            .min_w(zoomed(cx, DRAW_ZOOM_VALUE))
            .px_0()
            .text_color(cx.theme().secondary_foreground)
            .accessibility_label(t("draw.zoom.reset"))
            .tooltip(t("draw.zoom.reset"))
            .child(div().text_size(zoomed(cx, TEXT_SMALL)).child(percent))
            .on_click(cx.listener(|this, _, _, cx| this.zoom_middle(1., cx)));
        let history = [true, false].map(|back| self.history_button(back, cx));
        let theme = cx.theme();
        div()
            .absolute()
            .left(px(SPACE_3))
            .bottom(px(SPACE_3))
            .h_flex()
            .items_center()
            .p(px(DRAW_BAR_PADDING))
            .rounded(px(RADIUS_LG))
            .border_1()
            .border_color(theme.input)
            .bg(theme.popover)
            .occlude()
            .child(
                less_box
                    .child(less.on_click(cx.listener(|this, _, _, cx| this.zoom_step(false, cx)))),
            )
            .child(
                div()
                    .debug_selector(|| "draw-zoom-reset".to_owned())
                    .child(value),
            )
            .child(
                more_box
                    .child(more.on_click(cx.listener(|this, _, _, cx| this.zoom_step(true, cx)))),
            )
            .child(all_box.child(all.on_click(cx.listener(|this, _, _, cx| this.show_all(cx)))))
            .child(rule(cx))
            .children(history)
    }

    fn board(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let empty = matches!(&self.sheet, Some(Ok(Sheet { layers, .. })) if layers.is_empty());
        let cursor = match (self.dragging, self.space) {
            (Some(_), _) => Some(CursorStyle::ClosedHand),
            (None, true) => Some(CursorStyle::OpenHand),
            _ => match self.tool() {
                Tool::Hand => Some(CursorStyle::OpenHand),
                Tool::Eraser => Some(CursorStyle::Crosshair),
                Tool::Text => Some(CursorStyle::IBeam),
                tool => tool.draws().then_some(CursorStyle::Crosshair),
            },
        };
        let surface = self.surface(cx);
        let bar = self.zoom_bar(cx);
        let tools = self.toolbar(cx);
        let panel = self.style_panel(window, cx);
        let field = self.text_field(cx);
        let links = self.link_icons(cx);
        // Com um campo aberto as teclas são dele, também os atalhos do quadro.
        let typing = field.is_some() || self.panel.typing();
        div()
            .id("draw-board")
            .debug_selector(|| "draw-board".to_owned())
            .when(!typing, |this| this.key_context(KEY_CONTEXT))
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(cx.theme().background)
            .when_some(cursor, |this, cursor| this.cursor(cursor))
            .on_action(cx.listener(|this, _: &LinkElement, window, cx| this.pick_link(window, cx)))
            .on_action(cx.listener(|this, arrange: &Arrange, window, cx| {
                this.act(window, cx, |editor| editor.run(arrange.0))
            }))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::paste))
            .on_drop(cx.listener(Self::drop_files))
            .on_scroll(cx.listener(Self::wheel))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.field.is_some() || this.panel.typing() {
                    return;
                }
                // Num botão do painel ou da barra, Enter é dele.
                if event.keystroke.key == "enter" && !this.focus.is_focused(window) {
                    return;
                }
                this.hold_space(true, &event.keystroke.key, cx);
                this.key(&event.keystroke, window, cx);
            }))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                this.hold_space(false, &event.keystroke.key, cx)
            }))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::press))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::pick))
            .on_mouse_move(cx.listener(Self::moved))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::drop_elements))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::drop_elements))
            .on_mouse_up(
                MouseButton::Middle,
                cx.listener(|this, _, _, cx| this.release_drag(cx)),
            )
            .child(surface)
            .when(empty && !typing, |this| {
                this.child(
                    div()
                        .debug_selector(|| "draw-empty".to_owned())
                        .absolute()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(zoomed(cx, TEXT_BODY))
                        .text_color(cx.theme().muted_foreground)
                        .text_center()
                        .child(t("draw.empty")),
                )
            })
            .children(links)
            .children(field)
            .child(bar)
            .child(tools)
            .children(panel)
            .context_menu(self.element_menu(cx))
            .into_any_element()
    }

    /// O arquivo que não abre: o motivo, a linha e o texto a um botão.
    fn failed(&self, error: Error, cx: &mut Context<Self>) -> AnyElement {
        let show_text = action_button("draw-show-text", t("draw.error.show_text"), cx)
            .track_focus(&self.focus)
            .on_click(cx.listener(|this, _, window, cx| {
                this.shows_text = true;
                this.note.update(cx, |note, cx| note.focus(window, cx));
                cx.notify();
            }));
        div()
            .debug_selector(|| "draw-error".to_owned())
            .v_flex()
            .items_start()
            .size_full()
            .px(zoomed(cx, SPACE_5))
            .pt(zoomed(cx, DISABLED_FILE_TOP))
            .gap(zoomed(cx, SPACE_1P5))
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_HEADING))
                    .font_semibold()
                    .child(t("draw.error.title")),
            )
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_BODY))
                    .line_height(relative(PLUGIN_OFF_LINE_HEIGHT))
                    .text_color(cx.theme().secondary_foreground)
                    .child(files::reason(error)),
            )
            .child(
                div()
                    .debug_selector(|| "draw-show-text".to_owned())
                    .mt(zoomed(cx, SPACE_2P5))
                    .child(show_text),
            )
            .into_any_element()
    }
}

impl Render for Board {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.shows_text {
            return div()
                .size_full()
                .child(self.note.clone())
                .into_any_element();
        }
        self.follow(cx);
        match self.error() {
            Some(error) => self.failed(error, cx),
            None => self.board(window, cx),
        }
    }
}
