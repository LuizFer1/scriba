//! O link de um elemento: Ctrl+K escolhe a nota ou o endereço, e o ícone no
//! canto de cima abre o que está ligado.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use scriba_core::links::{LinkKind, extract};
use scriba_shell::app::zoomed;
use scriba_shell::theme::metrics::{DRAW_LINK, DRAW_SWATCH_PLUS, RADIUS_MD, SPACE_1};
use scriba_shell::workspace::chrome::icon_button;

use super::Board;
use crate::edit::Quad;
use crate::scene::Element;

/// Para onde o ícone leva, como a janela segue um link: o alvo e se é de
/// wikilink. Vale o link do elemento ou, num texto, o primeiro escrito nele.
fn destination(element: &Element) -> Option<(String, bool)> {
    let link = element.link.as_deref().filter(|link| !link.is_empty());
    let written = link.or_else(|| element.source_text().filter(|text| text.contains("[[")))?;
    match extract(written).links.into_iter().next() {
        Some(found) => {
            let fragment = found.fragment.map(|one| format!("#{one}"));
            let target = found.target + &fragment.unwrap_or_default();
            Some((target, found.kind == LinkKind::Wiki))
        }
        // Um endereço solto; um texto sem link não leva a lugar nenhum.
        None => link.map(|link| (link.to_owned(), false)),
    }
}

impl Board {
    /// Pede a nota ou o endereço do único elemento escolhido.
    pub(super) fn pick_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(Ok(sheet)) = &self.sheet else {
            return;
        };
        let mut selected = sheet.editor.selected();
        let (Some(element), None) = (selected.next(), selected.next()) else {
            return;
        };
        let (id, linked) = (element.id.clone(), element.link.is_some());
        let board = cx.weak_entity();
        let run = Rc::new(
            move |link: Option<String>, window: &mut Window, cx: &mut App| {
                board
                    .update(cx, |board, cx| {
                        board.act(window, cx, |editor| editor.link(&id, link));
                    })
                    .ok();
            },
        );
        let note = self.note.clone();
        self.context
            .workspace
            .update(cx, |workspace, cx| {
                if let Some(from) = workspace.path_of(&note) {
                    workspace.pick_link(from, linked, run, window, cx);
                }
            })
            .ok();
    }

    fn follow_element(
        &mut self,
        (target, wiki): (String, bool),
        new_tab: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (note, workspace) = (self.note.clone(), self.context.workspace.clone());
        // Fora daqui: trocar de aba volta ao quadro, que grava o que falta.
        window.defer(cx, move |window, cx| {
            workspace
                .update(cx, |workspace, cx| {
                    workspace.follow_link_from(&note, &target, wiki, new_tab, window, cx);
                })
                .ok();
        });
    }

    /// Um botão logo acima e à direita de cada elemento com link, fora das
    /// alças da escolha. Some durante um gesto, para não lhe tomar o ponteiro.
    pub(super) fn link_icons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(Ok(sheet)) = &self.sheet else {
            return Vec::new();
        };
        if self.busy() || self.dragging.is_some() {
            return Vec::new();
        }
        let side = f32::from(zoomed(cx, DRAW_LINK));
        // Perto da borda, o botão fica inteiro à vista.
        let most = self
            .size()
            .map(|room| (room as f32 - side - SPACE_1).max(SPACE_1));
        let view = self.camera.visible(self.size());
        let zoom = self.camera.zoom;
        let elements = sheet.editor.scene().elements.iter();
        let linked = elements
            .filter(|element| !element.is_deleted)
            .filter_map(|element| {
                let quad = Quad::of(element);
                let [x, y] = quad.corners()[1];
                let inside = (view.x..=view.x + view.width).contains(&x)
                    && (view.y..=view.y + view.height).contains(&y);
                let to = inside.then(|| destination(element))??;
                Some((quad.badge(f64::from(side), zoom), to))
            });
        linked
            .enumerate()
            .map(|(ix, ([x, y], to))| {
                let left = (x * zoom + self.camera.pan[0]) as f32 - side / 2.;
                let top = (y * zoom + self.camera.pan[1]) as f32 - side / 2.;
                let (left, top) = (left.clamp(SPACE_1, most[0]), top.clamp(SPACE_1, most[1]));
                let label = SharedString::from(to.0.clone());
                let button = icon_button(
                    ("draw-link", ix),
                    IconName::Link,
                    DRAW_LINK,
                    DRAW_SWATCH_PLUS,
                    false,
                    cx,
                )
                .text_color(cx.theme().link)
                .tooltip(label.clone())
                .accessibility_label(label)
                .on_click(cx.listener(
                    move |this, event: &ClickEvent, window, cx| {
                        this.follow_element(
                            to.clone(),
                            event.modifiers().secondary(cx),
                            window,
                            cx,
                        );
                    },
                ));
                div()
                    .debug_selector(move || format!("draw-link-{ix}"))
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .rounded(px(RADIUS_MD))
                    .border_1()
                    .border_color(cx.theme().input)
                    .bg(cx.theme().popover)
                    .occlude()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(button)
                    .into_any_element()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use super::{Element, destination};

    fn element(json: serde_json::Value) -> Element {
        Element::new(json.as_object().cloned().unwrap_or_default())
    }

    #[test]
    fn the_element_link_wins_over_the_one_in_the_text() {
        let to = |json| destination(&element(json));
        let text = serde_json::json!({"type": "text", "text": "ver [[Plano#Fim|o fim]]"});
        assert_eq!(to(text), Some(("Plano#Fim".into(), true)));
        let both = serde_json::json!({"type": "text", "text": "[[A]]", "link": "[[B]]"});
        assert_eq!(to(both), Some(("B".into(), true)));
        for url in ["https://x.org/a", "javascript:alert(1)"] {
            let linked = serde_json::json!({"type": "ellipse", "link": url});
            assert_eq!(to(linked), Some((url.into(), false)));
        }
        let plain = serde_json::json!({"type": "text", "text": "a [[ b", "link": ""});
        assert_eq!(to(plain), None);
    }
}
