//! A linha de título de um callout: ícone do grupo e nome, na cor do grupo.

use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::*;
use scriba_core::preview::CalloutKind;

use super::Row;
use crate::editor::MarkdownEditor;
use crate::theme::callout_color;

fn icon(kind: CalloutKind) -> IconName {
    match kind {
        CalloutKind::Note => IconName::Pencil,
        CalloutKind::Abstract => IconName::ClipboardList,
        CalloutKind::Info => IconName::Info,
        CalloutKind::Todo => IconName::CircleCheck,
        CalloutKind::Tip => IconName::Flame,
        CalloutKind::Success => IconName::Check,
        CalloutKind::Question => IconName::CircleQuestionMark,
        CalloutKind::Warning => IconName::TriangleAlert,
        CalloutKind::Failure => IconName::X,
        CalloutKind::Danger => IconName::Zap,
        CalloutKind::Bug => IconName::Bug,
        CalloutKind::Example => IconName::List,
        CalloutKind::Quote => IconName::Quote,
    }
}

impl MarkdownEditor {
    /// O título: o texto escrito, ou o nome traduzido do grupo quando não há.
    pub(super) fn render_callout_title(
        &self,
        row: &Row,
        kind: CalloutKind,
        written: Option<AnyElement>,
        cx: &App,
    ) -> AnyElement {
        let color = callout_color(kind, cx);
        let size = self.appearance.font_size * 1.1;
        let name = kind.name();
        let icon = div()
            .flex_none()
            .child(Icon::new(icon(kind)).size(size).text_color(color));
        let icon = if row.keyed {
            icon.debug_selector(move || format!("callout-icon-{name}"))
        } else {
            icon
        };
        let title = written.unwrap_or_else(|| {
            let label = self.labels.callout(kind);
            div()
                .debug_selector(|| "callout-name".into())
                .child(label)
                .into_any_element()
        });
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(self.appearance.font_size * 0.5)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(color)
            .child(icon)
            .child(div().flex().flex_1().min_w_0().child(title))
            .into_any_element()
    }
}
