//! O estado vazio da lista: num vault sem tarefas, ensina pelo exemplo o que
//! se escreve e como o Scriba mostra; com filtro, uma frase.

use super::*;
use gpui_kit::component::StyledExt as _;
use scriba_shell::app::zoomed;
use scriba_shell::keycaps::keycaps;
use scriba_shell::plugins::is_on;
use scriba_shell::theme::metrics::{
    EMPTY_COLUMN_WIDTH, EMPTY_ICON, PROPERTY_SMALL_TEXT, RADIUS_LG, SNIPPET_LINE_HEIGHT, SPACE_1,
    SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_3, SPACE_4, TASK_CHECKBOX, TASK_EMPTY_ICON_BOX,
    TASK_EMPTY_TOP, TASK_EMPTY_WIDTH, TEXT_BODY, TEXT_CAPTION, TEXT_LARGE, VIEW_TITLE,
};
use scriba_shell::views::header::{outline_button, primary_button};
use scriba_shell::workspace::{empty_state, run_command, shortcut};

impl TaskPanel {
    /// Estado vazio no início da coluna, onde a lista começaria.
    pub(super) fn render_empty(&self, cx: &App) -> Div {
        let scan = self.scan.read(cx);
        let fresh = self.vault.read(cx).fs.is_some()
            && scan.is_ready()
            && !self.is_filtered(cx)
            && task_facts::shown_tasks(scan).next().is_none();
        if fresh {
            self.render_welcome(cx)
        } else {
            empty_state(
                IconName::ListChecks,
                self.empty_text(cx),
                "".into(),
                None,
                cx,
            )
            .w(zoomed(cx, EMPTY_COLUMN_WIDTH))
        }
    }

    /// Sem tarefas no vault: o que se escreve, o que aparece e duas ações.
    fn render_welcome(&self, cx: &App) -> Div {
        let theme = cx.theme();
        let (muted, secondary) = (theme.muted_foreground, theme.secondary_foreground);
        let lang = scriba_shell::i18n::language();
        let due = self.today.tomorrow().unwrap_or(self.today);
        let label = |key: &str| {
            div()
                .text_size(zoomed(cx, TEXT_CAPTION))
                .text_color(muted)
                .child(t(key))
        };
        let written = |task: &str, field: String| {
            div()
                .font_family(theme.mono_font_family.clone())
                .text_size(zoomed(cx, TEXT_BODY))
                .line_height(relative(1.7))
                .child(format!("- [ ] {task} "))
                .child(div().text_color(muted).child(field))
                .h_flex()
        };
        let shown = |task: SharedString, icon: Option<Div>, due: Option<SharedString>| {
            div()
                .h_flex()
                .gap(zoomed(cx, SPACE_2P5))
                .text_size(zoomed(cx, TEXT_LARGE))
                .child(
                    div()
                        .flex_none()
                        .size(zoomed(cx, TASK_CHECKBOX))
                        .rounded(px(4.))
                        .border(px(1.5))
                        .border_color(muted),
                )
                .children(icon)
                .child(div().flex_1().child(task))
                .children(due.map(|due| {
                    div()
                        .text_size(zoomed(cx, PROPERTY_SMALL_TEXT))
                        .text_color(secondary)
                        .child(due)
                }))
        };
        let (first, second) = (
            t("tasks.empty.example.first"),
            t("tasks.empty.example.second"),
        );
        let example = div()
            .v_flex()
            .mt(zoomed(cx, SPACE_2P5))
            .rounded(px(RADIUS_LG))
            .border_1()
            .border_color(theme.border)
            .overflow_hidden()
            .child(
                div()
                    .v_flex()
                    .px(zoomed(cx, SPACE_4))
                    .py(zoomed(cx, 14.))
                    .gap(px(2.))
                    .bg(theme.sidebar)
                    .child(label("tasks.empty.you_write").mb(zoomed(cx, SPACE_1)))
                    .child(written(&first, format!("[due:: {due}]")))
                    .child(written(&second, "[priority:: high]".into())),
            )
            .child(
                div()
                    .v_flex()
                    .px(zoomed(cx, SPACE_4))
                    .pt(zoomed(cx, SPACE_3))
                    .pb(zoomed(cx, 14.))
                    .gap(zoomed(cx, SPACE_2))
                    .border_t_1()
                    .border_color(theme.border)
                    .child(label("tasks.empty.scriba_shows"))
                    .child(shown(
                        first.clone(),
                        None,
                        Some(labels::short_date(lang, due)),
                    ))
                    .child(shown(
                        second.clone(),
                        Some(
                            div().child(
                                Icon::new(IconName::ChevronUp)
                                    .size(zoomed(cx, 15.))
                                    .text_color(theme.warning),
                            ),
                        ),
                        None,
                    )),
            );
        let daily = primary_button(
            "tasks-empty-daily",
            IconName::CalendarDays,
            t("cmd.daily"),
            cx,
        )
        .on_click(run_command("note.daily", &self.workspace));
        let new_note = outline_button("tasks-empty-new", IconName::FilePlus, t("cmd.note_new"), cx)
            .on_click(run_command("note.new", &self.workspace));
        div()
            .v_flex()
            .w(zoomed(cx, TASK_EMPTY_WIDTH))
            .pt(zoomed(cx, TASK_EMPTY_TOP))
            .gap(zoomed(cx, SPACE_2P5))
            .line_height(relative(scriba_shell::theme::metrics::CANVAS_LINE_HEIGHT))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(zoomed(cx, TASK_EMPTY_ICON_BOX))
                    .rounded(px(RADIUS_LG))
                    .border_1()
                    .border_color(theme.border)
                    .bg(theme.popover)
                    .child(
                        Icon::new(IconName::ListChecks)
                            .size(zoomed(cx, EMPTY_ICON))
                            .text_color(secondary),
                    ),
            )
            .child(
                div()
                    .mt(zoomed(cx, SPACE_1P5))
                    .text_size(zoomed(cx, VIEW_TITLE))
                    .font_semibold()
                    .child(t("tasks.empty.title")),
            )
            .child(
                div()
                    .text_size(zoomed(cx, TEXT_LARGE))
                    .line_height(relative(SNIPPET_LINE_HEIGHT))
                    .text_color(secondary)
                    .child(t("tasks.empty.text")),
            )
            .child(example)
            .child(
                div()
                    .h_flex()
                    .mt(zoomed(cx, 14.))
                    .gap(zoomed(cx, SPACE_2))
                    // Sem Diárias e no avulso não há nota diária.
                    .when(
                        is_on(cx, "daily") && !self.vault.read(cx).mode.is_standalone(),
                        |this| {
                            this.child(
                                div()
                                    .debug_selector(|| "tasks-empty-daily".to_owned())
                                    .child(daily),
                            )
                        },
                    )
                    .child(
                        div()
                            .debug_selector(|| "tasks-empty-new".to_owned())
                            .child(new_note),
                    )
                    // Um atalho só, o da nota nova, no fim da linha.
                    .child(div().flex_1())
                    .children(shortcut("note.new", cx).map(|keys| keycaps(&keys, cx))),
            )
    }

    fn is_filtered(&self, cx: &App) -> bool {
        !self.text.read(cx).value().is_empty() || !self.tag.read(cx).value().is_empty()
    }

    pub(super) fn empty_text(&self, cx: &App) -> SharedString {
        if self.vault.read(cx).fs.is_none() {
            return t("tasks.empty.no_vault");
        }
        if !self.scan.read(cx).is_ready() {
            return t("tasks.loading");
        }
        t(match self.filter {
            _ if self.is_filtered(cx) => "tasks.empty.search",
            Filter::All | Filter::Open => "tasks.empty.all",
            Filter::Today => "tasks.empty.today",
            Filter::Upcoming => "tasks.empty.upcoming",
            Filter::Overdue => "tasks.empty.overdue",
            Filter::NoDate => "tasks.empty.no_date",
            Filter::Done => "tasks.empty.done",
        })
    }
}
