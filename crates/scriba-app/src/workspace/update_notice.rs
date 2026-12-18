//! O aviso de atualização pronta: aparece uma vez por download, no canto da
//! janela, com "Reiniciar agora". Dispensado, resta o ponto na engrenagem e a
//! página Atualizações.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, WindowExt as _, h_flex};
use gpui_kit::*;

use super::Workspace;
use crate::i18n::{t, tf};
use crate::update;

impl Workspace {
    /// Mostra o aviso quando uma versão nova acaba de ficar pronta, e o tira
    /// quando ela deixa de estar.
    pub(super) fn announce_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let update::Status::Ready(version) = update::status(cx) else {
            // A versão saiu (atualizações desligadas, por exemplo): o aviso também.
            if self.announced_update.take().is_some() {
                cx.defer_in(window, |_, window, cx| {
                    window.remove_notification::<Self>(cx)
                });
            }
            return;
        };
        if self.announced_update.as_ref() == Some(&version) {
            return;
        }
        self.announced_update = Some(version.clone());
        let workspace = cx.entity().downgrade();
        let notice = Notification::new()
            .id::<Self>()
            .icon(Icon::new(IconName::Download).text_color(cx.theme().ring))
            .title(tf(
                "update.notice.title",
                &[("version", &version.to_string())],
            ))
            .message(t("update.notice.text"))
            .placement(Anchor::BottomRight)
            .autohide(false)
            .content(move |_, _, cx| {
                let workspace = workspace.clone();
                h_flex()
                    .debug_selector(|| "update-notice".to_owned())
                    .justify_end()
                    .gap_2()
                    .mt_3()
                    .child(
                        Button::new("update-notice-later")
                            .ghost()
                            .small()
                            .label(t("update.notice.later"))
                            .on_click(
                                cx.listener(|notice, _, window, cx| notice.dismiss(window, cx)),
                            ),
                    )
                    .child(
                        div()
                            .debug_selector(|| "update-notice-restart".to_owned())
                            .child(
                                Button::new("update-notice-restart")
                                    .primary()
                                    .small()
                                    .label(t("update.notice.restart"))
                                    .on_click(move |_, window, cx| {
                                        workspace
                                            .update(cx, |workspace, cx| {
                                                workspace.restart_to_update(window, cx)
                                            })
                                            .ok();
                                    }),
                            ),
                    )
                    .into_any_element()
            });
        cx.defer_in(window, |_, window, cx| window.push_notification(notice, cx));
    }
}
