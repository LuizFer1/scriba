//! Edição dos atalhos (D22): capturar a combinação, avisar conflitos e voltar
//! ao padrão. As mudanças valem na hora, sem reiniciar.

use crate::theme::metrics::TextCaption as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::setting::{SettingGroup, SettingItem, SettingPage};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::search::keywords;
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

/// Teclas que, com Shift, o sistema pode entregar já como outro caractere.
const SHIFTABLE: &str = "0123456789`-=[]\\;',./ç~´";

/// Em vários layouts Ctrl+Shift+1 chega como `ctrl-!`. Volta à forma com Shift,
/// a mesma dos padrões, para o conflito ser visto e o atalho se ler bem.
/// `delivered` diz como um atalho chega pelo teclado em uso.
fn with_shift(typed: &Keystroke, delivered: impl Fn(&str) -> Option<Keystroke>) -> String {
    let plain = typed.unparse(OperatingSystem::Linux);
    if typed.modifiers.shift {
        return plain;
    }
    let mut modifiers = typed.modifiers;
    modifiers.shift = true;
    SHIFTABLE
        .chars()
        .map(|base| {
            Keystroke {
                modifiers,
                key: base.to_string(),
                key_char: None,
            }
            .unparse(OperatingSystem::Linux)
        })
        .find(|candidate| {
            delivered(candidate)
                .is_some_and(|d| d.key == typed.key && d.modifiers == typed.modifiers)
        })
        .unwrap_or(plain)
}

/// Como o teclado em uso entrega o atalho escrito em `keys`.
fn delivered(keys: &str, cx: &App) -> Option<Keystroke> {
    KeyBinding::load(keys, Box::new(NoAction), None, false, None, cx)
        .ok()?
        .keystrokes()
        .first()
        .map(|stroke| stroke.inner().clone())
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

/// `Ctrl+Shift+P, Alt+K` desenhado como teclas: um quadro por tecla.
fn keycaps(shown: &str, cx: &App) -> Div {
    let theme = cx.theme();
    let (border, background) = (theme.border, theme.muted);
    let cap = |key: &str| {
        div()
            .px_1()
            .border_1()
            .border_color(border)
            .bg(background)
            .rounded_sm()
            .text_caption()
            .child(key.to_owned())
    };
    let mut caps = div().h_flex().flex_wrap().gap_1();
    for (index, combination) in shown.split(", ").enumerate() {
        if index > 0 {
            caps = caps.child(div().text_caption().child("/"));
        }
        // Um acorde (`Ctrl+K Ctrl+S`) são várias teclas em sequência.
        for (stroke_index, stroke) in combination.split_whitespace().enumerate() {
            let mut keys: Vec<&str> = stroke.split('+').collect();
            if stroke.ends_with('+') {
                keys.retain(|key| !key.is_empty());
                keys.push("+");
            }
            caps = caps
                .when(stroke_index > 0, |this| this.ml_1())
                .children(keys.into_iter().map(cap));
        }
    }
    caps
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
            let keys = with_shift(keystroke, |keys| delivered(keys, cx));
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
        let group = SharedString::from(format!("keyboard-row-{index}"));
        let editing = matches!(&self.state,
            State::Recording { command: c, .. } | State::Conflict { command: c, .. } if *c == command);

        let buttons = div()
            .h_flex()
            .gap_1()
            .group_hover(group.clone(), |style| style.opacity(1.))
            // Discretos, não ocultos: quem navega por Tab os vê ao chegar.
            .when(!editing, |this| this.opacity(0.4))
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
        let actions = div()
            .h_flex()
            .flex_none()
            .gap_2()
            .child(if bound.is_empty() {
                div().text_color(muted).child(t("settings.keyboard.none"))
            } else {
                keycaps(&shown, cx)
            })
            .child(buttons);

        let note = match &self.state {
            State::Recording {
                command: recording,
                refused,
                ..
            } if *recording == command => Some(
                div()
                    .text_caption()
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
                    .text_caption()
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
            .group(group)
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
                            .child(div().text_caption().text_color(muted).child(command)),
                    )
                    .child(actions),
            )
            .children(note)
            .when(shared, |this| {
                this.child(
                    div()
                        .text_caption()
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
        let mut areas: Vec<(&str, Vec<Div>)> = Vec::new();
        for (index, command) in ids.into_iter().enumerate() {
            let area = command.split('.').next().unwrap_or(command);
            let row = self.row(index, command, cx);
            match areas.iter_mut().find(|(name, _)| *name == area) {
                Some((_, rows)) => rows.push(row),
                None => areas.push((area, vec![row])),
            }
        }
        let muted = cx.theme().muted_foreground;
        let sections = areas.into_iter().map(|(area, rows)| {
            div()
                .v_flex()
                .gap_1()
                .child(
                    div()
                        .text_caption()
                        .text_color(muted)
                        .child(t(&format!("settings.keyboard.area.{area}"))),
                )
                .children(rows)
        });
        let (left, right): (Vec<_>, Vec<_>) =
            sections.enumerate().partition(|(index, _)| index % 2 == 0);
        let column = |sections: Vec<(usize, Div)>| {
            div()
                .v_flex()
                .flex_1()
                .min_w_0()
                .gap_4()
                .children(sections.into_iter().map(|(_, section)| section))
        };
        div()
            .track_focus(&self.focus)
            .v_flex()
            .w_full()
            .gap_2()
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
            .child(
                div()
                    .h_flex()
                    .items_start()
                    .gap_6()
                    .child(column(left))
                    .child(column(right)),
            )
    }
}

pub(super) fn keyboard_page(editor: &Entity<KeyboardEditor>) -> SettingPage {
    SettingPage::new(t("settings.keyboard"))
        .icon(Icon::new(IconName::Keyboard))
        .description(t("settings.keyboard.help"))
        .resettable(false)
        .group(keyboard_group(editor))
}

fn keyboard_group(editor: &Entity<KeyboardEditor>) -> SettingGroup {
    SettingGroup::new()
        .item(
            SettingItem::render(|_, _, _| {
                div()
                    .id("open-settings-file")
                    .cursor_pointer()
                    .text_sm()
                    .underline()
                    .child(t("settings.keyboard.open_file"))
                    .on_click(|_, _, cx| app::open_config_folder(cx))
            })
            .keywords(keywords("settings.keyboard.open_file", None)),
        )
        .item(
            SettingItem::render({
                let keyboard = editor.clone();
                move |_, _, _| keyboard.clone()
            })
            .keywords(keywords(
                "settings.keyboard",
                Some("settings.keyboard.help"),
            )),
        )
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use gpui_kit::{TestAppContext, VisualTestContext};

    use gpui_kit::{Keystroke, OperatingSystem};

    use super::{KeyboardEditor, State, with_shift};
    use crate::app;
    use crate::settings::Settings;

    fn press(cx: &mut VisualTestContext, keys: &str) {
        cx.simulate_keystrokes(keys);
        cx.run_until_parked();
    }

    fn chosen(cx: &mut VisualTestContext, command: &str) -> Option<String> {
        cx.update(|_, cx| app::settings(cx).keybindings.get(command).cloned())
    }

    #[test]
    fn a_shifted_character_is_stored_as_shift_and_the_key() {
        let stroke = |keys: &str| Keystroke::parse_with_os(keys, OperatingSystem::Linux).unwrap();
        // Um teclado em que Shift+1 dá "!" e Shift+6 dá a tecla morta "¨".
        let delivered = |keys: &str| {
            Some(stroke(match keys {
                "ctrl-shift-1" => "ctrl-!",
                "ctrl-shift-6" => "ctrl-¨",
                other => other,
            }))
        };
        assert_eq!(with_shift(&stroke("ctrl-!"), delivered), "ctrl-shift-1");
        assert_eq!(with_shift(&stroke("ctrl-¨"), delivered), "ctrl-shift-6");
        assert_eq!(with_shift(&stroke("ctrl-k"), delivered), "ctrl-k");
        assert_eq!(
            with_shift(&stroke("ctrl-shift-x"), delivered),
            "ctrl-shift-x"
        );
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
