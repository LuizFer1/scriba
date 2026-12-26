//! O desenho da página de atalhos: busca e filtro no alto, os grupos em duas
//! colunas e, em cada linha, o comando, as teclas e o que dá para fazer.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::search::fold_text;

use super::keyboard::{Filter, KeyboardEditor, State, assign, title};
use super::parts;
use crate::app::{self, zoomed};
use crate::commands::shell::{self, Commands, Handler};
use crate::commands::{Command, area_of, display_keys};
use crate::i18n::{t, tf};
use crate::keycaps::{keycaps, keys};
use crate::plugins;
use crate::theme::metrics::{
    KEYBOARD_BUTTON, KEYBOARD_CAPTURE, KEYBOARD_COLUMN_GAP, KEYBOARD_COLUMN_MIN,
    KEYBOARD_CONFLICT_ROW, KEYBOARD_FILTER_SEGMENT, KEYBOARD_GROUP_TOP, KEYBOARD_ROW,
    KEYBOARD_SEARCH, RADIUS_MD, SEGMENT_TEXT, SETTINGS_MENU_ITEM, SPACE_0P5, SPACE_1, SPACE_1P5,
    SPACE_2, SPACE_2P5, SPACE_3, SPACE_4, TEXT_CAPTION, TEXT_LARGE, TEXT_SMALL,
};
use crate::workspace::chrome::segmented_sized;
use crate::workspace::panel_parts::field;

/// Os grupos do desenho e as áreas de comando que cada um junta. Os três
/// primeiros vão na coluna da esquerda.
const GROUPS: [(&str, &[&str]); 6] = [
    ("files", &["note", "folder", "vault", "file", "base"]),
    (
        "tabs",
        &["tab", "view", "palette", "nav", "workspace", "graph"],
    ),
    ("appearance", &["theme", "settings", "app", "update"]),
    ("editor", &["editor", "query", "template", "properties"]),
    ("format", &["format"]),
    (
        "tasks",
        &["tasks", "time", "alarm", "pomodoro", "calendar", "report"],
    ),
];
const LEFT: usize = 3;
const FILTERS: [(Filter, &str); 3] = [
    (Filter::All, "all"),
    (Filter::Changed, "changed"),
    (Filter::Unbound, "unbound"),
];

/// O grupo que o comando diz ou o da área dele, com as exceções do desenho:
/// tema e zoom vão para Aparência.
fn group_of(command: &Command<Handler>) -> usize {
    if command.id.starts_with("view.theme") || command.id.starts_with("view.zoom") {
        return 2;
    }
    let area = area_of(command.id);
    GROUPS
        .iter()
        .position(|(group, areas)| match command.group {
            Some(asked) => asked == *group,
            None => areas.contains(&area),
        })
        .unwrap_or(1)
}

/// Um comando como a lista o mostra.
struct Shortcut {
    command: &'static str,
    /// A posição do grupo em [`GROUPS`].
    group: usize,
    name: SharedString,
    /// As combinações, já como se leem (`Ctrl+Shift+P`).
    keys: Vec<String>,
    changed: bool,
    /// O plugin desligado que traz o comando.
    off: Option<&'static str>,
    /// Atalho que ele guarda e que ficou com outro comando.
    lost: Option<(String, &'static str)>,
}

/// Sem espaços nem `+`, para "ctrl k" e "Ctrl+K" darem no mesmo.
fn squeeze(text: &str) -> String {
    fold_text(text).replace([' ', '+'], "")
}

impl Shortcut {
    fn shows(&self, filter: Filter, query: &str) -> bool {
        let kept = match filter {
            Filter::All => true,
            Filter::Changed => self.changed,
            // A um comando desligado não dá para dar um.
            Filter::Unbound => self.off.is_none() && self.keys.is_empty(),
        };
        kept && (query.is_empty()
            || fold_text(&self.name).contains(&fold_text(query))
            || self.command.contains(&fold_text(query))
            || self
                .keys
                .iter()
                .any(|keys| squeeze(keys).contains(&squeeze(query))))
    }
}

fn shortcuts(cx: &App) -> Vec<Shortcut> {
    let commands = cx.global::<Commands>();
    let chosen = &app::settings(cx).keybindings;
    let keymap = &commands.keymap;
    commands
        .registry
        .iter_all()
        .map(|(owner, command, on)| Shortcut {
            command: command.id,
            group: group_of(command),
            name: t(command.title_key),
            keys: if on {
                keymap
                    .bindings
                    .iter()
                    .filter(|binding| binding.command == command.id)
                    .map(|binding| display_keys(&binding.keys))
                    .collect()
            } else {
                let stored = command.stored_keys(chosen);
                stored.into_iter().map(display_keys).collect()
            },
            changed: chosen.contains_key(command.id),
            off: (!on).then_some(owner),
            lost: keymap
                .lost
                .iter()
                .find(|(binding, _)| binding.command == command.id)
                .map(|(binding, to)| (binding.keys.clone(), *to)),
        })
        .collect()
}

/// Um comando de plugin desligado: apagado, com as teclas guardadas e sem o
/// que fazer com ele.
fn off_row(index: usize, shortcut: &Shortcut, plugin: &str, cx: &App) -> Stateful<Div> {
    let theme = cx.theme();
    let (muted, command) = (theme.muted_foreground, shortcut.command);
    let note = tf(
        "settings.keyboard.off",
        &[("plugin", &plugins::title(plugin))],
    );
    let shown = shortcut.keys.join(" ");
    div()
        .id(("keyboard-row", index))
        .debug_selector(|| format!("keyboard-off-{command}"))
        .h_flex()
        .h(zoomed(cx, KEYBOARD_ROW))
        .px(zoomed(cx, SPACE_2P5))
        .gap(zoomed(cx, SPACE_3))
        .border_t_1()
        .border_color(theme.border)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(muted)
                .child(shortcut.name.clone()),
        )
        .child(
            div()
                .flex_none()
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(muted)
                .child(note),
        )
        .when(!shortcut.keys.is_empty(), |this| {
            this.child(
                div()
                    .debug_selector(move || format!("keyboard-off-keys-{shown}"))
                    .flex_none()
                    .child(bound_keys(&shortcut.keys, cx)),
            )
        })
}

/// Os botões pequenos das linhas, discretos.
fn action(id: impl Into<ElementId>, label: SharedString, cx: &App) -> Button {
    Button::new(id)
        .ghost()
        .h(zoomed(cx, KEYBOARD_BUTTON))
        .px(zoomed(cx, SPACE_2))
        .rounded(px(RADIUS_MD - 1.))
        .text_size(zoomed(cx, TEXT_SMALL))
        .text_color(cx.theme().secondary_foreground)
        .child(label)
}

/// As combinações lado a lado, ligadas por "ou".
fn bound_keys(shown: &[String], cx: &App) -> Div {
    let muted = cx.theme().muted_foreground;
    div()
        .h_flex()
        .gap(zoomed(cx, SPACE_2))
        .children(shown.iter().enumerate().flat_map(|(index, keys)| {
            let or = (index > 0).then(|| {
                div()
                    .text_size(zoomed(cx, TEXT_CAPTION))
                    .text_color(muted)
                    .child(t("settings.keyboard.or"))
                    .into_any_element()
            });
            or.into_iter().chain([keycaps(keys, cx).into_any_element()])
        }))
}

impl KeyboardEditor {
    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let selected = FILTERS
            .iter()
            .position(|(filter, _)| *filter == self.filter);
        let items = FILTERS
            .iter()
            .map(|(_, name)| {
                (
                    format!("keyboard-filter-{name}"),
                    t(&format!("settings.keyboard.filter.{name}")),
                )
            })
            .collect();
        let this = cx.weak_entity();
        let pick = move |index: usize, _: &mut Window, cx: &mut App| {
            this.update(cx, |this, cx| {
                this.filter = FILTERS[index].0;
                cx.notify();
            })
            .ok();
        };
        let reset = parts::button(
            "keyboard-reset-all",
            t("settings.keyboard.reset_all"),
            Some(IconName::RotateCcw),
            false,
            cx,
        )
        .on_click(cx.listener(|this, _, _, cx| this.restore_all(cx)));
        let open_file = parts::button(
            "open-settings-file",
            t("settings.keyboard.open_file"),
            Some(IconName::ExternalLink),
            false,
            cx,
        )
        .on_click(|_, _, cx| app::open_config_folder(cx));
        // Na janela estreita, os botões descem e a busca encolhe.
        let buttons = div()
            .h_flex()
            .flex_wrap()
            .justify_end()
            .ml_auto()
            .max_w_full()
            .gap(zoomed(cx, SPACE_3))
            .child(div().debug_selector(|| "reset-all".to_owned()).child(reset))
            .child(
                div()
                    .debug_selector(|| "open-file".to_owned())
                    .child(open_file),
            );
        div()
            .h_flex()
            .flex_wrap()
            .mt(zoomed(cx, SPACE_4))
            .gap(zoomed(cx, SPACE_3))
            .child(
                div()
                    .debug_selector(|| "keyboard-search".to_owned())
                    .w(zoomed(cx, KEYBOARD_SEARCH))
                    .min_w_0()
                    .child(
                        field(&self.search, IconName::Search, SETTINGS_MENU_ITEM, cx)
                            .w_full()
                            .rounded(px(RADIUS_MD)),
                    ),
            )
            .child(segmented_sized(
                "keyboard-filter",
                items,
                selected,
                pick,
                (KEYBOARD_FILTER_SEGMENT, SEGMENT_TEXT),
                cx,
            ))
            .child(buttons)
    }

    fn row(&self, index: usize, shortcut: &Shortcut, cx: &mut Context<Self>) -> Stateful<Div> {
        let Shortcut {
            command,
            ref name,
            keys: ref shown,
            changed,
            ref lost,
            ..
        } = *shortcut;
        let theme = cx.theme();
        let (muted, warning, accent) = (theme.muted_foreground, theme.warning, theme.accent);
        let recording = match &self.state {
            State::Recording {
                command: c,
                refused,
                ..
            } if *c == command => Some(*refused),
            _ => None,
        };
        let conflict = match &self.state {
            State::Conflict {
                command: c,
                keys,
                other,
            } if *c == command => Some((keys, *other)),
            _ => None,
        };
        // A troca por confirmar ou a tecla que já ficou com outro.
        let lost = lost.as_ref().map(|(keys, other)| (keys, *other));
        let warned = conflict.or(lost);
        let group = SharedString::from(format!("keyboard-row-{index}"));
        let hover_only = |element: Div| {
            element
                .opacity(0.)
                .group_hover(group.clone(), |style| style.opacity(1.))
        };

        let name_cell = div()
            .v_flex()
            .justify_center()
            .w(relative(0.48))
            .min_w_0()
            .child(
                div()
                    .h_flex()
                    .gap(zoomed(cx, SPACE_2))
                    .child(div().truncate().child(name.clone()))
                    .when(changed, |this| {
                        this.child(
                            div()
                                .flex_none()
                                .text_size(zoomed(cx, TEXT_CAPTION))
                                .text_color(theme.link)
                                .child(t("settings.keyboard.changed")),
                        )
                    })
                    // Só sob o mouse, para o nome não encolher por causa do id.
                    .when(self.hovered == Some(index), |this| {
                        this.child(
                            parts::mono(command, TEXT_CAPTION, cx)
                                .flex_none()
                                .text_color(muted),
                        )
                    }),
            )
            .when_some(warned, |this, (keys, other)| {
                this.child(
                    div()
                        .debug_selector(|| format!("keyboard-conflict-{command}"))
                        .h_flex()
                        .mt(zoomed(cx, SPACE_1))
                        .gap(zoomed(cx, SPACE_1P5))
                        .text_size(zoomed(cx, TEXT_SMALL))
                        .text_color(warning)
                        .child(Icon::new(IconName::TriangleAlert).size(zoomed(cx, 14.)))
                        .child(tf(
                            "settings.keyboard.conflict",
                            &[
                                ("keys", &display_keys(keys)),
                                ("command", &title(other, cx)),
                            ],
                        )),
                )
            });

        let shared = shown
            .iter()
            .any(|keys| shell::used_elsewhere(command, keys, cx));
        let keys_cell = div()
            .id(("keyboard-keys", index))
            .h_flex()
            .w(relative(0.32))
            .min_w_0()
            .map(|this| match recording {
                Some(refused) => this.child(
                    // O anel é uma sombra cheia: o fundo da linha por cima deixa só o anel.
                    div()
                        .h_flex()
                        .flex_1()
                        .h(zoomed(cx, KEYBOARD_CAPTURE))
                        .px(zoomed(cx, SPACE_2P5))
                        .rounded(px(RADIUS_MD))
                        .border_1()
                        .border_color(theme.ring)
                        .shadow(parts::focus_ring(cx))
                        .bg(accent)
                        .text_size(zoomed(cx, TEXT_SMALL))
                        .whitespace_nowrap()
                        .when(refused, |this| this.text_color(warning))
                        .child(t(if refused {
                            "settings.keyboard.refused"
                        } else {
                            "settings.keyboard.press"
                        })),
                ),
                // O conflito mostra a combinação pendente, a que Substituir aplica.
                None if conflict.is_some() => {
                    let pending = conflict.map(|(keys, _)| display_keys(keys));
                    this.child(bound_keys(&Vec::from_iter(pending), cx))
                }
                None if shown.is_empty() => this.child(
                    div()
                        .text_size(zoomed(cx, TEXT_SMALL))
                        .text_color(muted)
                        .child(t("settings.keyboard.none")),
                ),
                None => this.child(bound_keys(shown, cx)),
            })
            .when(shared, |this| {
                this.tooltip(|window, cx| {
                    Tooltip::new(t("settings.keyboard.shared")).build(window, cx)
                })
            });

        let actions = div()
            .h_flex()
            .justify_end()
            .w(relative(0.2))
            .gap(px(SPACE_0P5))
            .map(|this| {
                if recording.is_some() {
                    return this.child(
                        div()
                            .h_flex()
                            .gap(zoomed(cx, SPACE_1P5))
                            .text_size(zoomed(cx, TEXT_CAPTION))
                            .text_color(muted)
                            .child(keys(["Esc"], cx))
                            .child(t("settings.keyboard.cancels")),
                    );
                }
                if conflict.is_some() {
                    return this
                        .child(
                            action(
                                ("keyboard-replace", index),
                                t("settings.keyboard.replace"),
                                cx,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.replace(cx))),
                        )
                        .child(
                            action(("keyboard-cancel", index), t("dialog.cancel"), cx)
                                .on_click(cx.listener(|this, _, _, cx| this.cancel(cx))),
                        );
                }
                this.child(hover_only(
                    div()
                        .h_flex()
                        .gap(px(SPACE_0P5))
                        .child(
                            div()
                                .debug_selector(|| format!("keyboard-change-{command}"))
                                .child(
                                    action(
                                        ("keyboard-change", index),
                                        t("settings.keyboard.change"),
                                        cx,
                                    )
                                    .on_click(cx.listener(
                                        move |this, _, window, cx| this.record(command, window, cx),
                                    )),
                                ),
                        )
                        .when(!shown.is_empty(), |this| {
                            this.child(
                                action(
                                    ("keyboard-remove", index),
                                    t("settings.keyboard.remove"),
                                    cx,
                                )
                                .on_click(cx.listener(
                                    move |this, _, _, cx| {
                                        this.cancel(cx);
                                        assign(command, Some(String::new()), cx);
                                    },
                                )),
                            )
                        }),
                ))
                .when(changed, |this| {
                    this.child(
                        action(("keyboard-reset", index), t("settings.keyboard.reset"), cx)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.cancel(cx);
                                assign(command, None, cx);
                            })),
                    )
                })
            });

        let height = if warned.is_some() {
            KEYBOARD_CONFLICT_ROW
        } else {
            KEYBOARD_ROW
        };
        let cell = zoomed(cx, SPACE_2P5);
        div()
            .id(("keyboard-row", index))
            .group(group)
            .h_flex()
            .h(zoomed(cx, height))
            .border_t_1()
            .border_color(theme.border)
            .map(|this| {
                if recording.is_some() {
                    this.bg(accent)
                } else {
                    this.hover(move |style| style.bg(accent))
                }
            })
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                let now = hovered.then_some(index);
                if *hovered || this.hovered == Some(index) {
                    this.hovered = now;
                    cx.notify();
                }
            }))
            .child(name_cell.px(cell))
            .child(keys_cell.px(cell))
            .child(actions.px(cell))
    }
}

impl Render for KeyboardEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value();
        let mut groups: [Vec<Stateful<Div>>; GROUPS.len()] = Default::default();
        for (index, shortcut) in shortcuts(cx).iter().enumerate() {
            if shortcut.shows(self.filter, &query) {
                let row = match shortcut.off {
                    Some(plugin) => off_row(index, shortcut, plugin, cx),
                    None => self.row(index, shortcut, cx),
                };
                groups[shortcut.group].push(row);
            }
        }
        let heading = cx.theme().secondary_foreground;
        let mut columns = [Vec::new(), Vec::new()];
        for (index, rows) in groups.into_iter().enumerate() {
            if rows.is_empty() {
                continue;
            }
            columns[usize::from(index >= LEFT)].push(
                div()
                    .v_flex()
                    .child(
                        div()
                            .pt(zoomed(cx, KEYBOARD_GROUP_TOP))
                            .pb(zoomed(cx, SPACE_2))
                            .px(zoomed(cx, SPACE_2P5))
                            .text_size(zoomed(cx, TEXT_SMALL))
                            .font_semibold()
                            .text_color(heading)
                            .child(t(&format!("settings.keyboard.group.{}", GROUPS[index].0))),
                    )
                    .children(rows),
            );
        }
        div()
            .track_focus(&self.focus)
            .v_flex()
            .w_full()
            .text_size(zoomed(cx, TEXT_LARGE))
            .child(self.toolbar(cx))
            .child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .items_start()
                    .mt(zoomed(cx, SPACE_1))
                    .gap_x(zoomed(cx, KEYBOARD_COLUMN_GAP))
                    .children(columns.into_iter().map(|column| {
                        div()
                            .v_flex()
                            .flex_1()
                            .flex_basis(zoomed(cx, KEYBOARD_COLUMN_MIN))
                            .min_w_0()
                            .children(column)
                    })),
            )
    }
}

#[cfg(test)]
#[path = "keyboard_view_tests.rs"]
mod tests;
