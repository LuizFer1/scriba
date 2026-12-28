//! Os gestos na janela: o que o mouse e o teclado pedem à máquina de
//! [`crate::edit`], o desenho da escolha e a escrita da cena no texto, depois de
//! uma pausa e sempre antes de o texto ser usado.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, WindowExt as _};
use gpui_kit::*;
use scriba_shell::i18n::tf;
use scriba_shell::theme::metrics::{DRAW_HANDLE, DRAW_HANDLE_RADIUS, DRAW_TIE};

use super::{Board, pictures};
use crate::edit::{self, Changes, Editor, Event, Grip, PAD, Point as ScenePoint, Quad, Tool};
use crate::files;
use crate::scene::{Error, Scene, Stamp};

/// A pausa depois do último gesto até a cena ir para o texto.
const SAVE_AFTER: Duration = Duration::from_millis(300);
/// Quanto o laço cobre o que está debaixo dele.
const LASSO_OPACITY: f32 = 0.1;

pub(super) fn stamp() -> Stamp {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now = now.unwrap_or_default();
    Stamp {
        updated: now.as_millis() as u64,
        nonce: now.subsec_nanos(),
    }
}

fn paint_lasso(area: Bounds<Pixels>, color: Hsla, window: &mut Window) {
    window.paint_quad(quad(
        area,
        px(0.),
        color.opacity(LASSO_OPACITY),
        px(1.),
        color,
        BorderStyle::default(),
    ));
}

/// Traça o contorno fechado por `corners`.
fn trace(corners: &[Point<Pixels>], width: Pixels, color: Hsla, window: &mut Window) {
    let Some((&first, rest)) = corners.split_first() else {
        return;
    };
    let mut path = PathBuilder::stroke(width);
    path.move_to(first);
    for &corner in rest {
        path.line_to(corner);
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

impl Board {
    pub(super) fn gesture(
        &mut self,
        event: Event,
        modifiers: Modifiers,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let modifiers = edit::Modifiers {
            shift: modifiers.shift,
            alt: modifiers.alt,
            ctrl: modifiers.secondary(cx),
        };
        let Some(Ok(sheet)) = &mut self.sheet else {
            return;
        };
        let changes = sheet.editor.pointer(event, modifiers);
        self.apply(changes, window, cx);
    }

    /// Um comando do painel ou de um atalho sobre a escolha.
    pub(crate) fn act(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        change: impl FnOnce(&mut Editor) -> Changes,
    ) {
        // O que estava por escrever vai antes, para ser um passo à parte.
        self.commit_text(window, cx);
        self.save(window, cx);
        let Some(Ok(sheet)) = &mut self.sheet else {
            return;
        };
        sheet.editor.stamp(stamp());
        let changes = change(&mut sheet.editor);
        self.apply(changes, window, cx);
    }

    /// Leva às imagens o que mudou na cena.
    pub(super) fn redraw(&mut self, changes: &Changes, cx: &mut Context<Self>) {
        // Desfazer uma criação só muda a ordem.
        let changed = !changes.elements.is_empty() || changes.order.is_some();
        if changed {
            self.forget_preview();
        }
        let Some(Ok(sheet)) = &mut self.sheet else {
            return;
        };
        if changed {
            self.edits += 1;
            // Aqui só a geometria; o desenho de novo vai com a próxima pintura.
            let gone = pictures::change(&mut sheet.layers, sheet.editor.scene(), changes);
            if let Some(gone) = gone {
                self.painting = None;
                for image in gone {
                    cx.drop_image(image, None);
                }
            }
        }
    }

    /// Leva à tela o que mudou na cena e, num gesto acabado, ao texto.
    pub(super) fn apply(&mut self, changes: Changes, window: &mut Window, cx: &mut Context<Self>) {
        self.redraw(&changes, cx);
        // Um gesto desfeito depois de ir para o texto também é escrito.
        let caught_up = !self.busy() && std::mem::take(&mut self.ahead);
        if changes.done || caught_up {
            self.schedule(window, cx);
        }
        self.sync_field(window, cx);
        cx.notify();
    }

    pub(super) fn scene_point(&self, at: Point<Pixels>) -> ScenePoint {
        self.camera.to_scene(self.local(at))
    }

    /// O botão esquerdo desceu no quadro.
    pub(super) fn grab(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // O gesto anterior vai para o texto antes de outro começar.
        self.save(window, cx);
        if let Some(Ok(sheet)) = &mut self.sheet {
            sheet.editor.stamp(stamp());
        }
        let down = Event::Down {
            at: self.scene_point(event.position),
            zoom: self.camera.zoom,
            clicks: event.click_count,
        };
        self.gesture(down, event.modifiers, window, cx);
    }

    pub(super) fn drag_elements(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.busy() {
            return;
        }
        // Sem o botão, ele foi solto fora da janela; a linha ponto a ponto
        // segue o ponteiro solto.
        let hovering = matches!(&self.sheet, Some(Ok(sheet)) if sheet.editor.by_points());
        let next = if hovering || event.pressed_button == Some(MouseButton::Left) {
            Event::Move {
                at: self.scene_point(event.position),
            }
        } else {
            Event::Up
        };
        self.gesture(next, event.modifiers, window, cx);
    }

    pub(super) fn drop_elements(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.release_drag(cx);
        self.gesture(Event::Up, event.modifiers, window, cx);
    }

    /// Enter, Esc e as setas.
    pub(super) fn key(&mut self, key: &Keystroke, window: &mut Window, cx: &mut Context<Self>) {
        let modified = key.modifiers.control || key.modifiers.alt || key.modifiers.platform;
        if modified {
            return;
        }
        let event = match key.key.as_str() {
            "escape" => Event::Cancel,
            "enter" => Event::Enter,
            "left" => Event::Nudge { by: [-1., 0.] },
            "right" => Event::Nudge { by: [1., 0.] },
            "up" => Event::Nudge { by: [0., -1.] },
            "down" => Event::Nudge { by: [0., 1.] },
            _ => return,
        };
        // Esc volta à Seleção mesmo sem nada escolhido.
        let leaves_tool = matches!(event, Event::Cancel) && self.tool() != Tool::Select;
        if !(leaves_tool || self.busy() || self.selected() > 0) {
            return;
        }
        cx.stop_propagation();
        self.gesture(event, key.modifiers, window, cx);
    }

    /// O texto da nota com o que o quadro mudou, e o que há no campo aberto.
    /// Nada, se não há o que mudar ou se o texto já não é o de onde a cena veio:
    /// aí vale o que veio de fora.
    pub(super) fn written(&self, cx: &App) -> Result<Option<String>, Error> {
        let Some(scene) = self.current(cx) else {
            return Ok(None);
        };
        let text = self.note.read(cx).text(cx);
        let new = scene.write(&text, stamp())?;
        Ok((new != text).then_some(new))
    }

    /// A cena como está na tela, com o texto aberto e o gesto em curso; nada,
    /// se o texto da nota já é outro.
    pub(super) fn current(&self, cx: &App) -> Option<Scene> {
        let sheet = self.sheet.as_ref()?.as_ref().ok()?;
        if sheet.revision != self.revision(cx) {
            return None;
        }
        Some(match self.typed(cx) {
            Some(value) => sheet.editor.scene_with(&value),
            None if self.busy() => sheet.editor.settled(),
            None => sheet.editor.scene().clone(),
        })
    }

    pub(super) fn schedule(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.unsaved = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SAVE_AFTER).await;
            this.update_in(cx, |this, window, cx| this.save(window, cx))
                .ok();
        }));
    }

    /// Se há um gesto ou um campo aberto por escrever; o gesto deixa de estar
    /// pendente.
    fn take_unsaved(&mut self) -> bool {
        self.unsaved.take().is_some() || self.field.is_some()
    }

    /// Escreve o que falta como uma edição, que a janela grava.
    pub(super) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.take_unsaved() {
            return;
        }
        match self.written(cx) {
            Ok(None) => {}
            Ok(Some(text)) => {
                self.note
                    .update(cx, |note, cx| note.edit_text(&text, window, cx));
                self.wrote(cx);
            }
            Err(error) if !self.refused => {
                self.refused = true;
                let reason = files::problem(error.problem);
                let message = tf("draw.not_saved", &[("reason", &reason)]);
                window.push_notification(Notification::warning(message), cx);
            }
            Err(_) => {}
        }
    }

    /// Como [`Board::save`], para quando a janela já vai usar o texto. Um gesto
    /// em curso vai como está: a aba pode estar fechando.
    pub(super) fn flush(&mut self, cx: &mut Context<Self>) {
        let busy = self.busy();
        if !(self.take_unsaved() || busy) {
            return;
        }
        if let Ok(Some(text)) = self.written(cx) {
            self.ahead = busy;
            self.note.update(cx, |note, cx| note.set_text(&text, cx));
            self.wrote(cx);
        }
    }

    /// O texto passou a dizer a cena em memória: não é preciso ler de novo.
    fn wrote(&mut self, cx: &mut Context<Self>) {
        let revision = self.revision(cx);
        self.refused = false;
        if let Some(Ok(sheet)) = &mut self.sheet {
            sheet.revision = revision;
            // Uma leitura em curso era do texto de antes.
            self.loading = None;
            self.asked = Some((revision, sheet.theme));
        }
        cx.notify();
    }

    /// As caixas e as alças dos escolhidos e o laço, por cima do desenho.
    pub(super) fn paint_selection(&self, window: &mut Window, cx: &App) {
        let Some(Ok(sheet)) = &self.sheet else {
            return;
        };
        let editor = &sheet.editor;
        if editor.typing().is_some() {
            return;
        }
        let zoom = self.camera.zoom;
        let origin = self.bounds.origin;
        let place = |[x, y]: ScenePoint| {
            let [x, y] = [x * zoom + self.camera.pan[0], y * zoom + self.camera.pan[1]];
            origin + point(px(x as f32), px(y as f32))
        };
        let color = cx.theme().link;
        let scale = window.scale_factor();
        // No meio de um pixel, a linha reta não se divide entre dois.
        let centered = |side: Pixels| px(((f32::from(side) * scale).floor() + 0.5) / scale);
        let ring = |corners: &[ScenePoint; 4], window: &mut Window| {
            let [a, b, ..] = corners;
            let straight = a[0] == b[0] || a[1] == b[1];
            let corners = corners.map(|corner| {
                let at = place(corner);
                if straight { at.map(centered) } else { at }
            });
            trace(&corners, px(1.), color, window);
        };
        if editor.selected().nth(1).is_some() {
            for element in editor.selected() {
                ring(&Quad::of(element).corners(), window);
            }
        }
        if let Some(around) = editor.quad() {
            ring(&around.grown(PAD / zoom).corners(), window);
        }
        if let Some((outline, tip)) = editor.tie_hint() {
            let [thick, radius, border] = DRAW_TIE.map(px);
            let outline: Vec<_> = outline.into_iter().map(place).collect();
            trace(&outline, thick, color.opacity(0.8), window);
            window.paint_quad(quad(
                Bounds::centered_at(place(tip), size(radius * 2., radius * 2.)),
                radius,
                cx.theme().background,
                border,
                color,
                BorderStyle::default(),
            ));
        }
        let half = px(DRAW_HANDLE / 2.);
        for (grip, at) in editor.grips(zoom) {
            let radius = if grip == Grip::Turn {
                half
            } else {
                px(DRAW_HANDLE_RADIUS)
            };
            let square = Bounds::new(
                place(at) - point(half, half),
                size(half + half, half + half),
            );
            window.paint_quad(quad(
                square,
                radius,
                cx.theme().background,
                px(1.),
                color,
                BorderStyle::default(),
            ));
        }
        if let Some(lasso) = editor.lasso() {
            let corner = [lasso.x + lasso.width, lasso.y + lasso.height];
            paint_lasso(
                Bounds::from_corners(place([lasso.x, lasso.y]), place(corner)),
                color,
                window,
            );
        }
    }
}
