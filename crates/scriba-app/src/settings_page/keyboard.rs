//! Edição dos atalhos (D22): capturar a combinação, avisar conflitos e voltar
//! ao padrão. As mudanças valem na hora, sem reiniciar.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::{self, AppState};
use crate::commands::shell::{self, Commands};
use crate::commands::{display_keys, same_keys};
use crate::i18n::{t, tf};

enum State {
    Idle,
    /// Esperando a combinação para `command`.
    Recording {
        command: &'static str,
        /// A última tecla não servia como atalho.
        refused: bool,
        _capture: Subscription,
    },
    /// `keys` já é de `other`: falta confirmar a troca.
    Conflict {
        command: &'static str,
        keys: String,
        other: &'static str,
    },
}

pub(super) struct KeyboardEditor {
    state: State,
    focus: FocusHandle,
    _subscription: Subscription,
}

fn is_function_key(key: &str) -> bool {
    key.strip_prefix('f')
        .is_some_and(|number| number.parse::<u8>().is_ok())
}

/// Grava o atalho escolhido (`None` volta ao padrão) e o liga.
fn assign(command: &str, keys: Option<String>, cx: &mut App) {
    app::update_settings(cx, |settings| match keys {
        Some(keys) => {
            settings.keybindings.insert(command.to_owned(), keys);
        }
        None => {
            settings.keybindings.remove(command);
        }
    });
    shell::rebind(cx);
}

fn title(command: &str, cx: &App) -> SharedString {
    match cx.global::<Commands>().registry.get(command) {
        Some(command) => t(command.title_key),
        None => command.to_owned().into(),
    }
}

impl KeyboardEditor {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            state: State::Idle,
            focus: cx.focus_handle(),
            _subscription: cx.observe_global::<AppState>(|_, cx| cx.notify()),
        }
    }

    fn record(&mut self, command: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let this = cx.weak_entity();
        let focus = self.focus.clone();
        let capture = cx.intercept_keystrokes(move |event, window, cx| {
            // Se o foco saiu daqui, a tecla segue para onde o usuário está.
            if !focus.is_focused(window) {
                this.update(cx, |this, cx| this.cancel(cx)).ok();
                return;
            }
            cx.stop_propagation();
            let keystroke = event.keystroke.clone();
            this.update(cx, |this, cx| this.captured(&keystroke, cx))
                .ok();
        });
        self.state = State::Recording {
            command,
            refused: false,
            _capture: capture,
        };
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.state = State::Idle;
        cx.notify();
    }

    fn captured(&mut self, keystroke: &Keystroke, cx: &mut Context<Self>) {
        let State::Recording {
            command,
            ref mut refused,
            ..
        } = self.state
        else {
            return;
        };
        let modifiers = keystroke.modifiers;
        let modified = modifiers.control || modifiers.alt || modifiers.platform;
        if keystroke.key == "escape" && !modified && !modifiers.shift {
            self.state = State::Idle;
        } else if modified || is_function_key(&keystroke.key) {
            let keys = keystroke.unparse(OperatingSystem::Linux);
            match shell::command_using(&keys, command, cx) {
                Some(other) => {
                    self.state = State::Conflict {
                        command,
                        keys,
                        other,
                    };
                }
                None => {
                    self.state = State::Idle;
                    assign(command, Some(keys), cx);
                }
            }
        } else {
            *refused = true;
        }
        cx.notify();
    }

    fn replace(&mut self, cx: &mut Context<Self>) {
        let State::Conflict {
            command,
            keys,
            other,
        } = std::mem::replace(&mut self.state, State::Idle)
        else {
            return;
        };
        app::update_settings(cx, |settings| {
            // Um padrão do outro já sai sozinho; só o que o usuário escolheu
            // para ele precisa ser apagado.
            if let Some(chosen) = settings.keybindings.get_mut(other)
                && same_keys(chosen, &keys)
            {
                chosen.clear();
            }
        });
        assign(command, Some(keys), cx);
        cx.notify();
    }

    fn restore_all(&mut self, cx: &mut Context<Self>) {
        self.state = State::Idle;
        app::update_settings(cx, |settings| settings.keybindings.clear());
        shell::rebind(cx);
        cx.notify();
    }

    fn row(&self, index: usize, command: &'static str, cx: &mut Context<Self>) -> Div {
        let commands = cx.global::<Commands>();
        let bound: Vec<String> = commands
            .keymap
            .bindings
            .iter()
            .filter(|binding| binding.command == command)
            .map(|binding| binding.keys.clone())
            .collect();
        let changed = app::settings(cx).keybindings.contains_key(command);
        let shared = bound
            .iter()
            .any(|keys| shell::used_elsewhere(command, keys, cx));
        let name = title(command, cx);
        let theme = cx.theme();
        let (muted, border, warning) = (theme.muted_foreground, theme.border, theme.warning);
        let shown = bound
            .iter()
            .map(|keys| display_keys(keys))
            .collect::<Vec<_>>()
            .join(", ");

        let actions = div()
            .h_flex()
            .flex_none()
            .gap_1()
            .child(if bound.is_empty() {
                div().text_color(muted).child(t("settings.keyboard.none"))
            } else {
                div().child(SharedString::from(shown))
            })
            .child(
                div()
                    .debug_selector(|| format!("keyboard-change-{command}"))
                    .child(
                        Button::new(("keyboard-change", index))
                            .ghost()
                            .xsmall()
                            .label(t("settings.keyboard.change"))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.record(command, window, cx)
                            })),
                    ),
            )
            .when(!bound.is_empty(), |this| {
                this.child(
                    Button::new(("keyboard-remove", index))
                        .ghost()
                        .xsmall()
                        .label(t("settings.keyboard.remove"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cancel(cx);
                            assign(command, Some(String::new()), cx);
                        })),
                )
            })
            .when(changed, |this| {
                this.child(
                    Button::new(("keyboard-reset", index))
                        .ghost()
                        .xsmall()
                        .label(t("settings.keyboard.reset"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.cancel(cx);
                            assign(command, None, cx);
                        })),
                )
            });

        let note = match &self.state {
            State::Recording {
                command: recording,
                refused,
                ..
            } if *recording == command => Some(
                div()
                    .text_xs()
                    .text_color(if *refused { warning } else { muted })
                    .child(t(if *refused {
                        "settings.keyboard.refused"
                    } else {
                        "settings.keyboard.press"
                    })),
            ),
            State::Conflict {
                command: conflicting,
                keys,
                other,
            } if *conflicting == command => Some({
                let (keys, taken_by) = (display_keys(keys), title(other, cx));
                div()
                    .h_flex()
                    .gap_2()
                    .text_xs()
                    .child(div().text_color(warning).child(tf(
                        "settings.keyboard.conflict",
                        &[("keys", &keys), ("command", &taken_by)],
                    )))
                    .child(
                        Button::new(("keyboard-replace", index))
                            .xsmall()
                            .label(t("settings.keyboard.replace"))
                            .on_click(cx.listener(|this, _, _, cx| this.replace(cx))),
                    )
                    .child(
                        Button::new(("keyboard-cancel", index))
                            .ghost()
                            .xsmall()
                            .label(t("dialog.cancel"))
                            .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                    )
            }),
            _ => None,
        };

        div()
            .v_flex()
            .w_full()
            .py_1()
            .border_b_1()
            .border_color(border)
            .child(
                div()
                    .h_flex()
                    .w_full()
                    .justify_between()
                    .gap_4()
                    .child(
                        div()
                            .v_flex()
                            .min_w_0()
                            .child(name)
                            .child(div().text_xs().text_color(muted).child(command)),
                    )
                    .child(actions),
            )
            .children(note)
            .when(shared, |this| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(muted)
                        .child(t("settings.keyboard.shared")),
                )
            })
    }
}

impl Render for KeyboardEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ids: Vec<&'static str> = cx
            .global::<Commands>()
            .registry
            .iter()
            .map(|command| command.id)
            .collect();
        let changed = !app::settings(cx).keybindings.is_empty();
        let rows: Vec<Div> = ids
            .into_iter()
            .enumerate()
            .map(|(index, command)| self.row(index, command, cx))
            .collect();
        div()
            .track_focus(&self.focus)
            .v_flex()
            .w_full()
            .when(changed, |this| {
                this.child(
                    div().h_flex().justify_end().child(
                        Button::new("keyboard-reset-all")
                            .ghost()
                            .xsmall()
                            .label(t("settings.keyboard.reset_all"))
                            .on_click(cx.listener(|this, _, _, cx| this.restore_all(cx))),
                    ),
                )
            })
            .children(rows)
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use gpui_kit::{TestAppContext, VisualTestContext};

    use super::{KeyboardEditor, State};
    use crate::app;
    use crate::settings::Settings;

    fn press(cx: &mut VisualTestContext, keys: &str) {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
    }

    fn chosen(cx: &mut VisualTestContext, command: &str) -> Option<String> {
        cx.update(|_, cx| app::settings(cx).keybindings.get(command).cloned())
    }

    #[gpui_kit::test]
    fn a_combination_is_captured_and_conflicts_ask_first(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            app::init(cx, Settings::default(), None);
        });
        let (editor, cx) = cx.add_window_view(|_, cx| KeyboardEditor::new(cx));
        let record = |cx: &mut VisualTestContext, command: &'static str| {
            cx.update(|window, cx| {
                editor.update(cx, |editor, cx| editor.record(command, window, cx))
            });
            cx.run_until_parked();
        };

        record(cx, "tab.close");
        press(cx, "k");
        assert_eq!(chosen(cx, "tab.close"), None, "uma letra só não é atalho");
        press(cx, "ctrl-alt-k");
        assert_eq!(chosen(cx, "tab.close").as_deref(), Some("ctrl-alt-k"));

        // Fora da captura as teclas não mudam nada.
        press(cx, "ctrl-alt-j");
        assert_eq!(chosen(cx, "tab.close").as_deref(), Some("ctrl-alt-k"));

        record(cx, "note.new");
        press(cx, "escape");
        assert_eq!(chosen(cx, "note.new"), None);

        record(cx, "note.new");
        press(cx, "ctrl-alt-k");
        assert_eq!(chosen(cx, "note.new"), None, "espera a confirmação");
        editor.read_with(cx, |editor, _| {
            assert!(matches!(
                editor.state,
                State::Conflict {
                    other: "tab.close",
                    ..
                }
            ));
        });
        cx.update(|_, cx| editor.update(cx, |editor, cx| editor.replace(cx)));
        assert_eq!(chosen(cx, "note.new").as_deref(), Some("ctrl-alt-k"));
        assert_eq!(chosen(cx, "tab.close").as_deref(), Some(""));

        cx.update(|_, cx| editor.update(cx, |editor, cx| editor.restore_all(cx)));
        assert_eq!(chosen(cx, "note.new"), None);
    }
}
