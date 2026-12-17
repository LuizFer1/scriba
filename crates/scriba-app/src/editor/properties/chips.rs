//! Uma lista do frontmatter como etiquetas: Enter ou vírgula acrescenta,
//! o X ou Backspace no campo vazio tira. A gravação segue o estilo da lista
//! no arquivo (em linha ou em bloco).

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::*;
use scriba_core::frontmatter::{Property, Value};

use crate::editor::MarkdownEditor;

/// As etiquetas de uma propriedade; um texto só vale uma lista separada por vírgula.
fn items(property: &Property) -> Vec<String> {
    match &property.value {
        Some(Value::List(items)) => items.clone(),
        Some(Value::Scalar(text)) => split(text),
        _ => Vec::new(),
    }
}

fn split(text: &str) -> Vec<String> {
    text.split(',')
        .map(|item| item.trim().to_owned())
        .filter(|item| !item.is_empty())
        .collect()
}

impl MarkdownEditor {
    fn write_items(&mut self, key: &str, items: Vec<String>, cx: &mut Context<Self>) {
        self.set_property(key, Some(Value::List(items)), cx);
    }

    /// Acrescenta o texto do campo como etiquetas (as que a lista ainda não
    /// tem) e esvazia o campo.
    pub(super) fn add_chips(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some((input, property)) = self.field_input(index) else {
            return;
        };
        let (key, mut items) = (property.key.clone(), items(property));
        let before = items.len();
        for item in split(&input.read(cx).value()) {
            if !items.contains(&item) {
                items.push(item);
            }
        }
        self.reset_field(index, window, cx);
        if items.len() > before {
            self.write_items(&key, items, cx);
        }
    }

    /// Uma vírgula digitada fecha a etiqueta.
    pub(super) fn split_chips(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let typed = self.is_list_field(index)
            && self
                .field_input(index)
                .is_some_and(|(input, _)| input.read(cx).value().contains(','));
        if typed {
            self.add_chips(index, window, cx);
        }
    }

    /// Tira a etiqueta `at`.
    fn remove_chip(&mut self, index: usize, at: usize, cx: &mut Context<Self>) {
        let Some((_, property)) = self.field_input(index) else {
            return;
        };
        let (key, mut items) = (property.key.clone(), items(property));
        if at < items.len() {
            items.remove(at);
            self.write_items(&key, items, cx);
        }
    }

    /// Backspace no campo vazio tira a última etiqueta. `false` se há texto
    /// no campo (a tecla é dele) ou não há etiqueta.
    pub(super) fn pop_chip(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        let Some((input, property)) = self.field_input(index) else {
            return false;
        };
        let count = items(property).len();
        let pop = count > 0 && input.read(cx).value().is_empty() && self.is_list_field(index);
        if pop {
            self.remove_chip(index, count - 1, cx);
        }
        pop
    }

    /// As etiquetas, cada uma com seu X, e o campo para a próxima.
    pub(super) fn chips_editor(
        &self,
        index: usize,
        property: &Property,
        input: &Entity<InputState>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let surface = cx.theme().popover;
        let chips = items(property).into_iter().enumerate().map(|(at, item)| {
            // O X cobre o fim da etiqueta só sob o mouse: parada, ela tem a largura do texto.
            self.chip(item, cx)
                .debug_selector(move || format!("chip-{index}-{at}"))
                .group("chip")
                .relative()
                .child(
                    div()
                        .debug_selector(move || format!("chip-remove-{index}-{at}"))
                        .absolute()
                        .top_0()
                        .right_0()
                        .h_full()
                        .flex()
                        .items_center()
                        .rounded(px(4.))
                        .bg(surface)
                        .opacity(0.)
                        .group_hover("chip", |style| style.opacity(1.))
                        .child(
                            Button::new(("chip-remove", index * 1000 + at))
                                .xsmall()
                                .ghost()
                                .icon(IconName::X)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.remove_chip(index, at, cx)
                                })),
                        ),
                )
        });
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .children(chips)
            .child(
                // Sem moldura: só aparece o que se digita para a próxima etiqueta.
                div()
                    .debug_selector(move || format!("chip-input-{index}"))
                    .min_w(px(80.))
                    .child(Input::new(input).small().appearance(false)),
            )
            .into_any_element()
    }
}
