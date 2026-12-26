//! A repetição e os lembretes do formulário, com o aviso de série.

use gpui_kit::component::Icon;
use gpui_kit::component::tooltip::Tooltip;

use super::*;
use scriba_shell::theme::metrics::{
    DIALOG_SEGMENT, RADIUS_MD, RADIUS_SM, REMINDER_CHIP, STEPPER_BUTTON, STEPPER_VALUE,
    TEXT_CAPTION,
};
use scriba_shell::workspace::chrome::segmented_sized;

const FREQUENCIES: [(Option<Frequency>, &str); 5] = [
    (None, "calendar.dialog.repeat.none"),
    (Some(Frequency::Daily), "calendar.dialog.repeat.daily"),
    (Some(Frequency::Weekly), "calendar.dialog.repeat.weekly"),
    (Some(Frequency::Monthly), "calendar.dialog.repeat.monthly"),
    (Some(Frequency::Yearly), "calendar.dialog.repeat.yearly"),
];

/// O maior "A cada" que o passo aceita.
const MAX_INTERVAL: u32 = 999;

/// Um lembrete por extenso: "10 min antes", "1 h antes", "2 dias antes".
fn reminder_label(minutes: u32) -> SharedString {
    let (key, count) = match minutes {
        0 => return t("calendar.reminder.now"),
        m if m % 1440 == 0 => ("days", m / 1440),
        m if m % 60 == 0 => ("hours", m / 60),
        m => ("minutes", m),
    };
    let form = if count == 1 { "one" } else { "other" };
    tf(
        &format!("calendar.reminder.{key}.{form}"),
        &[("count", &count.to_string())],
    )
}

/// A unidade de "A cada", no número certo: "semana", "semanas".
fn unit_label(frequency: Frequency, count: u32) -> SharedString {
    let unit = match frequency {
        Frequency::Daily => "day",
        Frequency::Weekly => "week",
        Frequency::Monthly => "month",
        Frequency::Yearly => "year",
    };
    let form = if count == 1 { "one" } else { "other" };
    t(&format!("calendar.dialog.unit.{unit}.{form}"))
}

impl EventForm {
    pub(super) fn render_repeat(&self, cx: &mut Context<Self>) -> Div {
        let items = FREQUENCIES
            .iter()
            .enumerate()
            .map(|(index, (_, key))| (format!("event-repeat-{index}"), t(key)))
            .collect();
        let chosen = FREQUENCIES
            .iter()
            .position(|(frequency, _)| *frequency == self.frequency);
        let form = cx.entity().downgrade();
        let pick = move |index: usize, _: &mut Window, cx: &mut App| {
            form.update(cx, |form, cx| {
                form.frequency = FREQUENCIES[index].0;
                cx.notify();
            })
            .ok();
        };
        let size = (DIALOG_SEGMENT, TEXT_BODY);
        v_flex()
            .gap(zoomed(cx, SPACE_1P5))
            .child(self.label("calendar.dialog.repeat", cx))
            .child(segmented_sized("event-repeat", items, chosen, pick, size, cx).w_full())
    }

    /// "A cada" com o passo e a unidade, e "Até" ao lado.
    pub(super) fn render_interval(&self, frequency: Frequency, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (popover, input, secondary) = (theme.popover, theme.input, theme.secondary_foreground);
        let step = |id: &'static str, icon, by: i64, cx: &mut Context<Self>| {
            icon_button(id, icon, STEPPER_BUTTON, 14., false, cx).on_click(cx.listener(
                move |this, _, _, cx| {
                    let next = i64::from(this.interval) + by;
                    this.interval = next.clamp(1, i64::from(MAX_INTERVAL)) as u32;
                    cx.notify();
                },
            ))
        };
        let stepper = h_flex()
            .debug_selector(|| "event-interval".to_owned())
            .flex_none()
            .h(zoomed(cx, STEPPER_HEIGHT))
            .rounded(px(RADIUS_MD))
            .bg(popover)
            .border_1()
            .border_color(input)
            .child(step("event-interval-less", IconName::Minus, -1, cx))
            .child(
                div()
                    .w(zoomed(cx, STEPPER_VALUE))
                    .text_center()
                    .text_size(zoomed(cx, TEXT_BODY))
                    .child(self.interval.to_string()),
            )
            .child(step("event-interval-more", IconName::Plus, 1, cx));
        let every = v_flex()
            .gap(zoomed(cx, SPACE_1P5))
            .child(self.label("calendar.dialog.interval", cx))
            .child(
                h_flex()
                    .gap(zoomed(cx, SPACE_2))
                    .text_size(zoomed(cx, TEXT_BODY))
                    .text_color(secondary)
                    .child(stepper)
                    .child(unit_label(frequency, self.interval)),
            );
        let until = v_flex()
            .flex_1()
            .min_w_0()
            .gap(zoomed(cx, SPACE_1P5))
            .child(self.label("calendar.dialog.until", cx))
            .child(div().child(field(&self.until, IconName::Calendar, DIALOG_FIELD, cx)));
        self.under(
            Field::Repeat,
            h_flex()
                .gap(zoomed(cx, SPACE_3))
                .items_end()
                .child(every)
                .child(until),
            true,
            cx,
        )
    }

    /// Os lembretes como etiquetas, com "Adicionar" no fim.
    pub(super) fn render_reminders(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (popover, border, muted) = (theme.popover, theme.border, theme.muted_foreground);
        let chips: Vec<AnyElement> = self
            .reminders
            .iter()
            .enumerate()
            .map(|(index, &minutes)| {
                let name = format!("event-reminder-{index}");
                h_flex()
                    .id(SharedString::from(name.clone()))
                    .debug_selector(move || name)
                    .flex_none()
                    .h(zoomed(cx, REMINDER_CHIP))
                    .px(zoomed(cx, SPACE_2))
                    .gap(zoomed(cx, 5.))
                    .rounded(px(RADIUS_SM))
                    .bg(popover)
                    .border_1()
                    .border_color(border)
                    .text_size(zoomed(cx, TEXT_SMALL))
                    .cursor_pointer()
                    .tooltip(|window, cx| {
                        Tooltip::new(t("calendar.dialog.reminder_remove")).build(window, cx)
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.reminders.retain(|known| *known != minutes);
                        cx.notify();
                    }))
                    .child(Icon::new(IconName::Bell).size(zoomed(cx, 13.)))
                    .child(reminder_label(minutes))
                    .into_any_element()
            })
            .collect();
        let add = Button::new("event-reminder-add")
            .debug_selector(|| "event-reminder-add".into())
            .ghost()
            .h(zoomed(cx, 26.))
            .px(zoomed(cx, SPACE_2P5))
            .gap(zoomed(cx, SPACE_2))
            .text_size(zoomed(cx, TEXT_SMALL))
            .text_color(theme.secondary_foreground)
            .child(Icon::new(IconName::Plus).size(zoomed(cx, 15.)))
            .child(t("calendar.dialog.reminder_add"))
            .on_click(cx.listener(|this, _, window, cx| {
                this.take_new_reminder(window, cx);
                this.adding = true;
                this.new_reminder
                    .update(cx, |state, cx| state.focus(window, cx));
                cx.notify();
            }));
        let row = h_flex()
            .gap(zoomed(cx, SPACE_1P5))
            .flex_wrap()
            .children(chips)
            .when(self.adding, |row| {
                row.child(
                    div().w(zoomed(cx, DIALOG_TIME_FIELD)).child(
                        Styled::h(Input::new(&self.new_reminder), zoomed(cx, 26.))
                            .text_size(zoomed(cx, TEXT_SMALL)),
                    ),
                )
            })
            .child(add);
        let new = self.path.is_none() && self.base.kind == EventKind::Event;
        v_flex()
            .gap(zoomed(cx, SPACE_1P5))
            .child(self.label("calendar.dialog.reminder", cx))
            .child(self.under(Field::Reminders, row, true, cx))
            .when(new, |column| {
                column.child(
                    div()
                        .text_size(zoomed(cx, TEXT_CAPTION))
                        .text_color(muted)
                        .child(t("calendar.dialog.note_help")),
                )
            })
    }

    /// O aviso de série, numa caixa âmbar.
    pub(super) fn render_series(&self, alarm: bool, cx: &App) -> Div {
        let warning = cx.theme().warning;
        let (selector, key) = match alarm {
            true => ("event-series-alarm", "calendar.dialog.series.alarm"),
            false => ("event-series", "calendar.dialog.series"),
        };
        h_flex()
            .debug_selector(move || selector.to_owned())
            .items_start()
            .gap(zoomed(cx, SPACE_2))
            .px(zoomed(cx, SPACE_2P5))
            .py(zoomed(cx, SPACE_2))
            .rounded(px(RADIUS_MD))
            .bg(warning.opacity(0.10))
            .border_1()
            .border_color(warning.opacity(0.35))
            .text_size(zoomed(cx, TEXT_CAPTION))
            .line_height(relative(1.45))
            .text_color(warning)
            .child(Icon::new(IconName::TriangleAlert).size(zoomed(cx, 14.)))
            .child(div().flex_1().child(t(key)))
    }
}
