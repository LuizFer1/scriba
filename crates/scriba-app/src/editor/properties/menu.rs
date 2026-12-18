//! O menu de cada propriedade (renomear, remover, trocar o tipo) e o botão de
//! acrescentar uma nova.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _};
use gpui_kit::*;
use scriba_core::frontmatter::{PropertyType, fixed_type};

use crate::editor::{EditorMode, MarkdownEditor};
use crate::theme::metrics::PROPERTY_SMALL_TEXT;

const TYPES: [PropertyType; 6] = [
    PropertyType::Text,
    PropertyType::List,
    PropertyType::Number,
    PropertyType::Checkbox,
    PropertyType::Date,
    PropertyType::Datetime,
];

/// A chave que está sendo renomeada e o campo onde se digita o novo nome.
pub(in crate::editor) struct Rename {
    index: usize,
    key: String,
    state: Entity<InputState>,
    _subscription: Subscription,
}

impl MarkdownEditor {
    /// Troca o nome da chave por um campo; Enter ou sair confirma, Esc descarta.
    fn start_rename(
        &mut self,
        index: usize,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let state = cx.new(|cx| InputState::new(window, cx).default_value(key.to_owned()));
        state.update(cx, |state, cx| state.focus(window, cx));
        let subscription = cx.subscribe_in(&state, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.finish_rename(true, window, cx);
            }
        });
        self.property_fields.renaming = Some(Rename {
            index,
            key: key.to_owned(),
            state,
            _subscription: subscription,
        });
        cx.notify();
    }

    /// Encerra a renomeação, gravando o nome novo se `apply`.
    pub(super) fn finish_rename(
        &mut self,
        apply: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(rename) = self.property_fields.renaming.take() else {
            return;
        };
        let name = rename.state.read(cx).value().trim().to_owned();
        if apply && name != rename.key {
            self.rename_property(&rename.key, &name, cx);
        }
        // Tab já levou o foco adiante (o Blur chega depois): não o tome de volta.
        if rename.state.read(cx).focus_handle(cx).is_focused(window) {
            window.focus(&self.focus_handle, cx);
        }
        cx.notify();
    }

    /// O campo do novo nome, se a linha `index` é a que está em renomeação.
    pub(super) fn rename_input(&self, index: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rename = self
            .property_fields
            .renaming
            .as_ref()
            .filter(|r| r.index == index)?;
        Some(
            div()
                .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        this.finish_rename(false, window, cx);
                        cx.stop_propagation();
                    }
                }))
                .child(Input::new(&rename.state).small())
                .into_any_element(),
        )
    }

    /// O botão do menu da linha `index`, que mexe na chave `key`.
    pub(super) fn property_menu(
        &self,
        index: usize,
        key: &str,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        (self.mode == EditorMode::LivePreview).then(|| self.menu_button(index, key, cx))
    }

    fn menu_button(&self, index: usize, key: &str, cx: &mut Context<Self>) -> AnyElement {
        let editor = cx.entity().downgrade();
        let key = key.to_owned();
        let fixed = fixed_type(&key).is_some();
        let labels = self.labels.clone();
        let button = Button::new(SharedString::from(format!("property-menu-{index}")))
            .xsmall()
            .ghost()
            .icon(IconName::Ellipsis)
            .dropdown_menu(move |menu, window, cx| {
                let run = |act: fn(
                    &mut MarkdownEditor,
                    usize,
                    &str,
                    &mut Window,
                    &mut Context<MarkdownEditor>,
                )| {
                    let (editor, key) = (editor.clone(), key.clone());
                    move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                        editor
                            .update(cx, |this, cx| act(this, index, &key, window, cx))
                            .ok();
                    }
                };
                let menu = menu
                    .item(
                        PopupMenuItem::new(labels.menu[0].clone())
                            .on_click(run(Self::start_rename)),
                    )
                    .item(
                        PopupMenuItem::new(labels.menu[1].clone())
                            .on_click(run(|this, _, key, _, cx| this.set_property(key, None, cx))),
                    );
                if fixed {
                    return menu;
                }
                menu.submenu(labels.menu[2].clone(), window, cx, {
                    let (editor, key, labels) = (editor.clone(), key.clone(), labels.clone());
                    move |menu, _, _| {
                        TYPES.into_iter().fold(menu, |menu, ty| {
                            let (editor, key) = (editor.clone(), key.clone());
                            menu.item(
                                PopupMenuItem::new(labels.types[ty as usize].clone()).on_click(
                                    move |_, _, cx| {
                                        editor
                                            .update(cx, |this, cx| {
                                                this.set_property_type(&key, Some(ty), cx);
                                                cx.notify();
                                            })
                                            .ok();
                                    },
                                ),
                            )
                        })
                    }
                })
            });
        div()
            .debug_selector(move || format!("property-menu-box-{index}"))
            .flex_none()
            .child(button)
            .into_any_element()
    }

    /// O botão que acrescenta uma propriedade ao fim do bloco.
    pub(super) fn add_property_button(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        (self.mode == EditorMode::LivePreview).then(|| {
            Button::new("property-add")
                .ghost()
                .self_start()
                .h(self.scaled(32.))
                .px_1()
                .ml(-self.scaled(4.))
                .gap_2()
                .text_size(self.scaled(PROPERTY_SMALL_TEXT))
                .text_color(cx.theme().muted_foreground)
                .child(Icon::new(IconName::Plus).size(self.scaled(14.)))
                .child(self.labels.menu[3].clone())
                .on_click(cx.listener(|this, _, _, cx| this.add_properties(cx)))
                .into_any_element()
        })
    }
}
