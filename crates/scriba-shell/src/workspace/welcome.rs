//! A tela de boas-vindas, sem vault aberto: o que é e a ação principal à
//! esquerda e os vaults recentes à direita. A moldura, com a versão na barra de
//! baixo, é a das telas sem vault.

use std::path::PathBuf;
use std::sync::{Arc, LazyLock};

use crate::views::header::content;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::Zoned;

use super::Workspace;
use super::empty_pane::when;
use super::panels::VaultMode;
use super::render::shortcut;
use crate::app::{self, zoomed};
use crate::i18n::{t, tf};
use crate::keycaps::keycaps;
use crate::theme::metrics::*;

/// O ícone do Scriba, o mesmo do executável. Com o tamanho em que aparece: o
/// GPUI reduz a imagem sem suavizar, e o de 256 px ficaria serrilhado.
pub(super) static LOGO: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let svg = include_str!("../../../../packaging/icon/scriba.svg");
    let size = format!(r#"<svg width="{WELCOME_LOGO}" height="{WELCOME_LOGO}" "#);
    let svg = svg.replacen("<svg ", &size, 1);
    Arc::new(Image::from_bytes(ImageFormat::Svg, svg.into_bytes()))
});

/// A moldura das telas sem vault: `content` sobre a barra com a versão.
pub(super) fn opening_screen(content: Div, cx: &App) -> AnyElement {
    let theme = cx.theme();
    let version = crate::update::version().to_string();
    div()
        .v_flex()
        .flex_1()
        .min_h_0()
        .line_height(relative(CANVAS_LINE_HEIGHT))
        .child(content.v_flex().flex_1().min_h_0())
        .child(
            div()
                .h_flex()
                .flex_none()
                .h(zoomed(cx, STATUS_BAR_HEIGHT))
                .px(zoomed(cx, SPACE_3))
                .border_t_1()
                .border_color(theme.border)
                .bg(theme.status_bar)
                .text_size(zoomed(cx, TEXT_SMALL))
                .text_color(theme.secondary_foreground)
                .child(tf("welcome.version", &[("version", &version)])),
        )
        .into_any_element()
}

impl Workspace {
    fn render_recent_vault(
        &self,
        index: usize,
        path: PathBuf,
        now: &Zoned,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let (hover, muted) = (theme.accent, theme.muted_foreground);
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let opened = app::settings(cx)
            .vault_opened(&path)
            .map(|opened| when(opened, now));
        let group: SharedString = format!("recent-vault-{index}").into();
        let remove = path.clone();
        div()
            .id(("recent", index))
            .group(group.clone())
            .h_flex()
            .w_full()
            .h(zoomed(cx, WELCOME_RECENT_ROW))
            .pl(zoomed(cx, WELCOME_RECENT_INSET))
            .pr(zoomed(cx, SPACE_2P5))
            .gap(zoomed(cx, SPACE_3))
            .rounded(px(RADIUS_LG))
            .hover(|style| style.bg(hover))
            .child(
                Icon::new(IconName::Folder)
                    .size(zoomed(cx, 18.))
                    .text_color(muted),
            )
            .child(
                div()
                    .v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .truncate()
                            .text_size(zoomed(cx, TEXT_LARGE))
                            .font_semibold()
                            .child(name),
                    )
                    .child(
                        div()
                            .truncate()
                            .font_family(theme.mono_font_family.clone())
                            .text_caption()
                            .text_color(muted)
                            .child(path.display().to_string()),
                    ),
            )
            .children(opened.map(|opened| {
                div()
                    .flex_none()
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(muted)
                    .child(opened)
            }))
            // O ✕ só aparece na linha sob o mouse; o lugar dele fica reservado.
            .child(
                div()
                    .flex_none()
                    .size(zoomed(cx, SMALL_ICON_BUTTON))
                    .invisible()
                    .group_hover(group, |style| style.visible())
                    .child(
                        Button::new(("forget", index))
                            .ghost()
                            .w(zoomed(cx, SMALL_ICON_BUTTON))
                            .h(zoomed(cx, SMALL_ICON_BUTTON))
                            .text_color(theme.secondary_foreground)
                            .icon(Icon::new(IconName::X).size(zoomed(cx, 14.)))
                            .tooltip(t("welcome.remove_recent"))
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.stop_propagation();
                                app::update_settings(cx, |settings| settings.forget_vault(&remove));
                            })),
                    ),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                this.switch_vault(path.clone(), VaultMode::Normal, None, window, cx)
            }))
            .into_any_element()
    }

    fn render_intro(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let open = Button::new("open-folder")
            .primary()
            .h(zoomed(cx, WELCOME_BUTTON))
            .px(zoomed(cx, 14.))
            .font_semibold();
        let label = t("welcome.open_folder");
        let open = content(open, Some(IconName::FolderOpen), label, TEXT_BODY, cx)
            .on_click(cx.listener(|this, _, window, cx| this.pick_vault(window, cx)));
        div()
            .v_flex()
            .flex_none()
            .w(zoomed(cx, WELCOME_INTRO_WIDTH))
            .gap(zoomed(cx, SPACE_2P5))
            .child(img(LOGO.clone()).size(zoomed(cx, WELCOME_LOGO)))
            .child(
                div()
                    .mt(zoomed(cx, 14.))
                    .text_size(zoomed(cx, WELCOME_TITLE))
                    .line_height(relative(1.2))
                    .font_semibold()
                    .child(t("welcome.title")),
            )
            .child(
                div()
                    .text_size(zoomed(cx, CANVAS_TEXT))
                    .line_height(relative(SNIPPET_LINE_HEIGHT))
                    .text_color(theme.secondary_foreground)
                    .child(t("welcome.subtitle")),
            )
            .child(
                div()
                    .h_flex()
                    .mt(zoomed(cx, WELCOME_BUTTON_TOP))
                    .gap(zoomed(cx, SPACE_3))
                    .child(open)
                    .children(shortcut("vault.open", cx).map(|keys| keycaps(&keys, cx))),
            )
    }

    pub(super) fn render_welcome(&self, cx: &mut Context<Self>) -> AnyElement {
        let now = Zoned::now();
        let recent = app::settings(cx).recent_vaults.clone();
        let rows: Vec<AnyElement> = recent
            .into_iter()
            .enumerate()
            .map(|(index, path)| self.render_recent_vault(index, path, &now, cx))
            .collect();
        let intro = self.render_intro(cx);
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        let no_recent = rows.is_empty();
        let recent = div()
            .v_flex()
            .flex_none()
            .w(zoomed(cx, WELCOME_RECENT_WIDTH))
            .gap(zoomed(cx, SPACE_1))
            .child(
                div()
                    .pt(zoomed(cx, SPACE_1P5))
                    .pb(zoomed(cx, SPACE_2))
                    .px(zoomed(cx, WELCOME_RECENT_INSET))
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .text_color(muted)
                    .child(t("welcome.recent")),
            )
            .when(no_recent, |this| {
                this.child(
                    div()
                        .px(zoomed(cx, WELCOME_RECENT_INSET))
                        .text_color(muted)
                        .child(t("welcome.no_recent")),
                )
            })
            .children(rows);
        let columns = div()
            .h_flex()
            .items_start()
            .justify_center()
            .gap(zoomed(cx, WELCOME_GAP))
            .child(intro)
            .child(recent);
        let content = div()
            .id("welcome")
            .debug_selector(|| "welcome".to_owned())
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pt(zoomed(cx, WELCOME_TOP))
            .child(columns);
        opening_screen(div().child(content), cx)
    }
}
