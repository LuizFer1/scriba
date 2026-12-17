//! A tela de primeira execução, sem cofre aberto.

use crate::theme::metrics::{TextCaption as _, WELCOME_WIDTH};
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::Workspace;
use super::panels::VaultMode;
use crate::app;
use crate::commands::display_keys;
use crate::commands::shell::Commands;
use crate::i18n::t;

impl Workspace {
    pub(super) fn render_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let recent = app::settings(cx).recent_vaults.clone();
        let rows: Vec<AnyElement> = recent
            .into_iter()
            .enumerate()
            .map(|(index, path)| {
                let name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.display().to_string());
                let full = path.display().to_string();
                let (open, remove) = (path.clone(), path);
                let hover = cx.theme().accent;
                div()
                    .id(("recent", index))
                    .h_flex()
                    .w_full()
                    .gap_2()
                    .px_3()
                    .py_1p5()
                    .rounded(cx.theme().radius)
                    .hover(|style| style.bg(hover))
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().child(name))
                            .child(
                                div()
                                    .truncate()
                                    .text_caption()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(full),
                            ),
                    )
                    .child(
                        Button::new(("forget", index))
                            .ghost()
                            .xsmall()
                            .icon(Icon::new(IconName::X))
                            .tooltip(t("welcome.remove_recent"))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                app::update_settings(cx, |settings| settings.forget_vault(&remove));
                            })),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.switch_vault(open.clone(), VaultMode::Normal, None, window, cx)
                    }))
                    .into_any_element()
            })
            .collect();
        let open_keys = cx
            .global::<Commands>()
            .keymap
            .keys_for("vault.open")
            .map(display_keys);
        let theme = cx.theme();
        let no_recent = rows.is_empty();
        div()
            .id("welcome")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .child(
                div()
                    .h_flex()
                    .items_start()
                    .w_full()
                    .max_w(px(WELCOME_WIDTH))
                    .px_6()
                    .mx_auto()
                    .pt(px(96.))
                    .pb_8()
                    .gap_8()
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .gap_2()
                            .child(div().text_2xl().font_semibold().child(t("welcome.title")))
                            .child(
                                div()
                                    .text_color(theme.muted_foreground)
                                    .child(t("welcome.subtitle")),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .gap_3()
                                    .py_3()
                                    .child(
                                        Button::new("open-folder")
                                            .primary()
                                            .icon(Icon::new(IconName::FolderOpen))
                                            .label(t("welcome.open_folder"))
                                            .on_click(cx.listener(|this, _, window, cx| {
                                                this.pick_vault(window, cx)
                                            })),
                                    )
                                    .children(open_keys.map(Kbd::label)),
                            ),
                    )
                    .child(
                        div()
                            .v_flex()
                            .flex_1()
                            .gap_2()
                            .child(
                                div()
                                    .px_3()
                                    .text_caption()
                                    .text_color(theme.muted_foreground)
                                    .child(t("welcome.recent")),
                            )
                            .when(no_recent, |this| {
                                this.child(
                                    div()
                                        .px_3()
                                        .text_color(theme.muted_foreground)
                                        .child(t("welcome.no_recent")),
                                )
                            })
                            .children(rows),
                    ),
            )
            .into_any_element()
    }
}
