//! O formulário do evento: título, quando, repetição e lembretes, com o
//! cabeçalho e o rodapé do diálogo.

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::civil::Date;
use scriba_core::time::events::{Event, EventKind, Frequency};
use scriba_core::vault::VaultPath;

use super::{change_event, field_error, invalid_border, marked};
use crate::app::zoomed;
use crate::i18n::{t, tf};
use crate::keycaps::keys;
use crate::theme::metrics::{
    DIALOG_FIELD, DIALOG_HEADER, DIALOG_SEGMENT, DIALOG_TIME_FIELD, ICON_BUTTON, RADIUS_MD,
    RADIUS_SM, REMINDER_CHIP, SPACE_1, SPACE_1P5, SPACE_2, SPACE_2P5, SPACE_3, SPACE_4, SPACE_5,
    STEPPER_BUTTON, STEPPER_HEIGHT, STEPPER_VALUE, TEXT_BODY, TEXT_CAPTION, TEXT_SMALL,
};
use crate::views::alarms::{create_event_note, file_name};
use crate::views::calendar_model::{FormError, FormValues, hour24};
use crate::views::host;
use crate::workspace::chrome::{icon_button, segmented_sized, switch};
use crate::workspace::views::field;

const FREQUENCIES: [(Option<Frequency>, &str); 5] = [
    (None, "calendar.dialog.repeat.none"),
    (Some(Frequency::Daily), "calendar.dialog.repeat.daily"),
    (Some(Frequency::Weekly), "calendar.dialog.repeat.weekly"),
    (Some(Frequency::Monthly), "calendar.dialog.repeat.monthly"),
    (Some(Frequency::Yearly), "calendar.dialog.repeat.yearly"),
];

/// O maior "A cada" que o passo aceita.
const MAX_INTERVAL: u32 = 999;

/// Onde o erro aparece: embaixo do campo errado, ou no fim do formulário.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Field {
    Start,
    End,
    Repeat,
    Reminders,
    Form,
}

impl Field {
    fn of(error: FormError) -> Self {
        match error {
            FormError::StartDate | FormError::StartTime => Self::Start,
            FormError::EndTime | FormError::EndBeforeStart => Self::End,
            FormError::Interval | FormError::Until => Self::Repeat,
            FormError::Reminder => Self::Reminders,
        }
    }

    fn selector(self) -> &'static str {
        match self {
            Self::Start => "event-error-start",
            Self::End => "event-error-end",
            Self::Repeat => "event-error-repeat",
            Self::Reminders => "event-error-reminders",
            Self::Form => "event-error",
        }
    }
}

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

fn input(
    value: &str,
    placeholder: SharedString,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    let state = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
    let value = value.to_owned();
    state.update(cx, |input, cx| input.set_value(value, window, cx));
    state
}

/// Um botão de 32 px do rodapé.
fn footer_button(button: Button, label: SharedString, cx: &App) -> Button {
    button
        .h(zoomed(cx, STEPPER_HEIGHT))
        .px(zoomed(cx, SPACE_2P5))
        .text_size(zoomed(cx, TEXT_BODY))
        .child(label)
}

pub struct EventForm {
    path: Option<VaultPath>,
    base: Event,
    /// Como o formulário foi aberto; `None` num evento novo.
    initial: Option<FormValues>,
    /// O formato das datas no idioma ("%d/%m/%Y").
    date_format: SharedString,
    title: Entity<InputState>,
    start_date: Entity<InputState>,
    start_time: Entity<InputState>,
    end_date: Entity<InputState>,
    end_time: Entity<InputState>,
    all_day: bool,
    /// O fim tem data própria: o evento passa de um dia.
    spans_days: bool,
    frequency: Option<Frequency>,
    interval: u32,
    until: Entity<InputState>,
    reminders: Vec<u32>,
    /// O campo do lembrete novo, aberto por "Adicionar".
    new_reminder: Entity<InputState>,
    adding: bool,
    _leave_reminder: Subscription,
    error: Option<(Field, &'static str)>,
}

impl EventForm {
    pub(super) fn new(
        path: Option<VaultPath>,
        base: Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let hour24 = hour24(host::setting(cx, "time_format").as_ref());
        let values = FormValues::of(&base, hour24);
        let date_format = t("alarm.new.date_format");
        let date = |date: Option<Date>| {
            date.map(|date| date.strftime(date_format.as_ref()).to_string())
                .unwrap_or_default()
        };
        let name = path.as_ref().map_or("", |path| path.stem()).to_owned();
        let title = input(&name, t("calendar.default_name"), window, cx);
        title.update(cx, |input, cx| input.focus(window, cx));
        let example: SharedString = if hour24 { "HH:MM" } else { "H:MM AM" }.into();
        let day_hint = t("calendar.dialog.date_placeholder");
        let reminders = base.reminders.clone();
        let new_reminder = input("", t("calendar.dialog.reminder_minutes"), window, cx);
        // Ao sair do campo, o número vira etiqueta; vazio, o campo fecha.
        let leave = cx.subscribe_in(&new_reminder, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::Blur) && this.take_new_reminder(window, cx) {
                this.adding = false;
                cx.notify();
            }
        });
        Self {
            title,
            start_date: input(&date(values.start_date), day_hint.clone(), window, cx),
            start_time: input(&values.start_time, example.clone(), window, cx),
            end_date: input(&date(values.end_date), day_hint.clone(), window, cx),
            end_time: input(&values.end_time, example, window, cx),
            all_day: values.all_day,
            spans_days: values.end_date != values.start_date,
            frequency: values.frequency,
            interval: values.interval.parse().unwrap_or(1),
            until: input(&date(values.until), day_hint, window, cx),
            reminders,
            new_reminder,
            adding: false,
            _leave_reminder: leave,
            error: None,
            initial: path.is_some().then_some(values),
            date_format,
            path,
            base,
        }
    }

    /// A data de um campo; `Err` quando há texto que não é data.
    fn date(&self, state: &Entity<InputState>, cx: &App) -> Result<Option<Date>, ()> {
        let text = state.read(cx).value();
        match text.trim() {
            "" => Ok(None),
            text => Date::strptime(self.date_format.as_ref(), text)
                .map(Some)
                .map_err(|_| ()),
        }
    }

    /// O que o formulário diz, ou o campo e a chave do erro de uma data.
    fn values(&self, cx: &App) -> Result<FormValues, (Field, &'static str)> {
        let text = |state: &Entity<InputState>| state.read(cx).value().to_string();
        let start_date = self.date(&self.start_date, cx).unwrap_or(None);
        let end_date = match self.spans_days || self.all_day {
            true => self
                .date(&self.end_date, cx)
                .map_err(|_| (Field::End, "calendar.form.error.end_date"))?,
            false => start_date,
        };
        let until = self
            .date(&self.until, cx)
            .map_err(|_| (Field::Repeat, "calendar.form.error.until_date"))?;
        let reminders: Vec<String> = self.reminders.iter().map(u32::to_string).collect();
        Ok(FormValues {
            start_date,
            start_time: text(&self.start_time),
            end_date: end_date.or(start_date),
            end_time: text(&self.end_time),
            all_day: self.all_day,
            frequency: self.frequency,
            interval: match self.frequency {
                Some(_) => self.interval.to_string(),
                None => self
                    .initial
                    .as_ref()
                    .map(|initial| initial.interval.clone())
                    .unwrap_or_default(),
            },
            until,
            reminders: reminders.join(", "),
        })
    }

    pub fn error(&self) -> Option<&'static str> {
        self.error.map(|(_, key)| key)
    }

    /// Apaga a data de início, como quem limpa o campo.
    pub fn clear_start_date(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.start_date
            .update(cx, |state, cx| state.set_value("", window, cx));
    }

    fn fail(&mut self, field: Field, key: &'static str, cx: &mut Context<Self>) -> bool {
        self.error = Some((field, key));
        cx.notify();
        false
    }

    /// Junta aos lembretes o que está no campo de "Adicionar".
    fn take_new_reminder(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let text = self.new_reminder.read(cx).value().trim().to_owned();
        if text.is_empty() {
            return true;
        }
        let Ok(minutes) = text.parse::<u32>() else {
            return self.fail(Field::Reminders, FormError::Reminder.key(), cx);
        };
        if !self.reminders.contains(&minutes) {
            self.reminders.push(minutes);
            self.reminders.sort_unstable();
        }
        if matches!(self.error, Some((Field::Reminders, _))) {
            self.error = None;
        }
        self.new_reminder
            .update(cx, |state, cx| state.set_value("", window, cx));
        true
    }

    /// O Enter do diálogo: no campo do lembrete, só junta o lembrete.
    pub(super) fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self
            .new_reminder
            .read(cx)
            .focus_handle(cx)
            .is_focused(window)
        {
            self.take_new_reminder(window, cx);
            cx.notify();
            return false;
        }
        self.submit(window, cx)
    }

    /// Grava o evento. `false` mantém o diálogo aberto com o erro.
    pub(super) fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.take_new_reminder(window, cx) {
            return false;
        }
        let values = match self.values(cx) {
            Ok(values) => values,
            Err((field, key)) => return self.fail(field, key, cx),
        };
        let event = match values.build(&self.base, self.initial.as_ref()) {
            Ok(event) => event,
            Err(error) => return self.fail(Field::of(error), error.key(), cx),
        };
        let Some(workspace) = host::workspace(cx).and_then(|workspace| workspace.upgrade()) else {
            return true;
        };
        let title = file_name(&self.title.read(cx).value());
        let outcome = match &self.path {
            None => {
                let name = if title.is_empty() {
                    t("calendar.default_name").to_string()
                } else {
                    title
                };
                workspace.update(cx, |workspace, cx| {
                    create_event_note(workspace, &name, &event, cx)
                        .map(|_| ())
                        .map_err(|_| "calendar.error.create")
                })
            }
            Some(path) => {
                let initial = self.initial.as_ref();
                workspace.update(cx, |workspace, cx| {
                    // Os grupos mudados vão sobre o evento como está agora.
                    let changed = change_event(
                        workspace,
                        path,
                        |current| values.build(current, initial).ok(),
                        window,
                        cx,
                    );
                    if changed.is_ok() && !title.is_empty() && title != path.stem() {
                        // O título é o nome do arquivo: renomear atualiza os
                        // links. O shell avisa se não der.
                        workspace.rename(path, &title, false, window, cx);
                    }
                    changed
                })
            }
        };
        match outcome {
            Ok(()) => true,
            Err(key) => self.fail(Field::Form, key, cx),
        }
    }

    /// Fecha o diálogo e manda a nota para a lixeira, depois de confirmar.
    fn delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(path), Some(workspace)) = (self.path.clone(), host::workspace(cx)) else {
            return;
        };
        window.close_dialog(cx);
        workspace
            .update(cx, |workspace, cx| {
                workspace.confirm_delete(path, false, window, cx)
            })
            .ok();
    }

    fn open_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(path), Some(workspace)) = (self.path.clone(), host::workspace(cx)) else {
            return;
        };
        window.close_dialog(cx);
        workspace
            .update(cx, |workspace, cx| {
                workspace.open_at(&path, None, window, cx)
            })
            .ok();
    }

    /// Um rótulo de 13 px acima do campo.
    fn label(&self, key: &str, cx: &App) -> Div {
        div()
            .text_size(zoomed(cx, TEXT_SMALL))
            .text_color(cx.theme().secondary_foreground)
            .child(t(key))
    }

    /// Um campo de texto de 36 px, sem ícone.
    fn text_field(&self, state: &Entity<InputState>, cx: &App) -> Input {
        Styled::h(Input::new(state), zoomed(cx, DIALOG_FIELD))
            .px(zoomed(cx, SPACE_2P5))
            .text_size(zoomed(cx, TEXT_BODY))
            .bg(cx.theme().popover)
    }

    /// O campo com a borda e a mensagem do erro dele embaixo. Nas linhas de
    /// data e hora a borda fica só no campo errado (`outline` desligado).
    fn under(&self, at: Field, content: Div, outline: bool, cx: &App) -> Div {
        let failure = self.error.filter(|(field, _)| *field == at);
        v_flex()
            .gap(px(SPACE_1))
            .child(invalid_border(content, outline && failure.is_some(), cx))
            .when_some(failure, |column, (at, key)| {
                column.child(field_error(key, at.selector(), cx))
            })
    }

    /// Se o erro aberto é um destes: o campo dele fica com a borda danger.
    fn wrong(&self, errors: &[FormError]) -> bool {
        self.error
            .is_some_and(|(_, key)| errors.iter().any(|error| error.key() == key))
    }

    fn time_field(
        &self,
        selector: &'static str,
        state: &Entity<InputState>,
        wrong: bool,
        cx: &App,
    ) -> Div {
        div()
            .debug_selector(move || selector.to_owned())
            .flex_none()
            .w(zoomed(cx, DIALOG_TIME_FIELD))
            .child(marked(self.text_field(state, cx), wrong, cx))
    }

    fn date_field(&self, state: &Entity<InputState>, wrong: bool, cx: &App) -> Div {
        div().flex_1().min_w_0().child(marked(
            field(state, IconName::Calendar, DIALOG_FIELD, cx),
            wrong,
            cx,
        ))
    }

    fn all_day_switch(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("event-all-day")
            .debug_selector(|| "event-all-day".to_owned())
            .flex()
            .flex_none()
            .items_center()
            .h(zoomed(cx, DIALOG_FIELD))
            .gap(zoomed(cx, SPACE_2))
            .text_size(zoomed(cx, TEXT_BODY))
            .text_color(cx.theme().secondary_foreground)
            .cursor_pointer()
            .on_click(cx.listener(|this, _, _, cx| {
                this.all_day = !this.all_day;
                cx.notify();
            }))
            .child(switch(self.all_day, cx))
            .child(t("calendar.dialog.all_day"))
    }

    /// Início, fim e "Dia inteiro" na mesma linha. A data do fim só aparece
    /// quando o evento passa de um dia; sem ela, o fim é no dia do início.
    fn render_when(&self, alarm: bool, cx: &mut Context<Self>) -> Div {
        let end_date = self.spans_days || self.all_day;
        let start = h_flex()
            .gap(zoomed(cx, SPACE_2))
            .child(self.date_field(&self.start_date, self.wrong(&[FormError::StartDate]), cx))
            .when(!self.all_day || alarm, |row| {
                let wrong = self.wrong(&[FormError::StartTime]);
                row.child(self.time_field("event-start-time", &self.start_time, wrong, cx))
            });
        let start = v_flex()
            .flex_1()
            .min_w_0()
            .gap(zoomed(cx, SPACE_1P5))
            .child(self.label("calendar.dialog.start", cx))
            .child(self.under(Field::Start, start, false, cx));
        if alarm {
            return h_flex().child(start);
        }
        let end = h_flex()
            .gap(zoomed(cx, SPACE_2))
            .when(end_date, |row| {
                let wrong = self.wrong(&[FormError::EndBeforeStart]);
                row.child(self.date_field(&self.end_date, wrong, cx))
            })
            .when(!self.all_day, |row| {
                let wrong = self.wrong(&[FormError::EndTime, FormError::EndBeforeStart]);
                row.child(self.time_field("event-end-time", &self.end_time, wrong, cx))
            });
        let end = v_flex()
            .when(end_date, |end| end.flex_1().min_w_0())
            .gap(zoomed(cx, SPACE_1P5))
            .child(self.label("calendar.dialog.end", cx))
            .child(self.under(Field::End, end, false, cx));
        // Com as duas datas e as horas não sobra lugar: o interruptor desce.
        let crowded = end_date && !self.all_day;
        let row = h_flex()
            .gap(zoomed(cx, SPACE_3))
            .items_end()
            .child(start)
            .child(end)
            .when(!crowded, |row| row.child(self.all_day_switch(cx)));
        v_flex()
            .gap(zoomed(cx, SPACE_2))
            .child(row)
            .when(crowded, |when| when.child(self.all_day_switch(cx)))
    }

    fn render_repeat(&self, cx: &mut Context<Self>) -> Div {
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
    fn render_interval(&self, frequency: Frequency, cx: &mut Context<Self>) -> Div {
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
    fn render_reminders(&self, cx: &mut Context<Self>) -> Div {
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
    fn render_series(&self, alarm: bool, cx: &App) -> Div {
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

    fn render_header(&self, cx: &mut Context<Self>) -> Div {
        let title = match (&self.path, self.base.kind) {
            (None, _) => "calendar.dialog.new",
            (Some(_), EventKind::Event) => "calendar.dialog.edit",
            (Some(_), EventKind::Alarm) => "calendar.dialog.edit_alarm",
        };
        h_flex()
            .h(zoomed(cx, DIALOG_HEADER))
            .pl(zoomed(cx, SPACE_5))
            .pr(zoomed(cx, SPACE_3))
            .border_b_1()
            .border_color(cx.theme().border)
            .child(
                div()
                    .flex_1()
                    .text_size(zoomed(cx, 17.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t(title)),
            )
            .child(
                icon_button("event-close", IconName::X, ICON_BUTTON, 16., false, cx)
                    .tab_stop(false)
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
    }

    fn render_footer(&self, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme();
        let (secondary, danger) = (theme.secondary_foreground, theme.danger);
        let (popover, input) = (theme.popover, theme.input);
        let editing = self.path.is_some();
        let save = if editing {
            "calendar.dialog.save"
        } else {
            "calendar.dialog.create"
        };
        h_flex()
            .px(zoomed(cx, SPACE_5))
            .py(zoomed(cx, 14.))
            .gap(zoomed(cx, SPACE_2))
            .border_t_1()
            .border_color(theme.border)
            .when(editing, |footer| {
                footer
                    .child(
                        footer_button(
                            Button::new("event-delete").outline(),
                            t("calendar.dialog.delete"),
                            cx,
                        )
                        .px(zoomed(cx, 14.))
                        .bg(popover)
                        .border_color(input)
                        .text_color(danger)
                        .on_click(cx.listener(|this, _, window, cx| this.delete(window, cx))),
                    )
                    .child(
                        footer_button(
                            Button::new("event-open").ghost(),
                            t("calendar.dialog.open_note"),
                            cx,
                        )
                        .text_color(secondary)
                        .on_click(cx.listener(|this, _, window, cx| this.open_note(window, cx))),
                    )
            })
            .child(div().flex_1())
            .child(
                footer_button(Button::new("event-cancel").ghost(), t("tasks.cancel"), cx)
                    .text_color(secondary)
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                footer_button(Button::new("event-save").primary(), t(save), cx)
                    .px(zoomed(cx, 14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .on_click(cx.listener(|this, _, window, cx| {
                        if this.submit(window, cx) {
                            window.close_dialog(cx);
                        }
                    })),
            )
            .child(keys(["Enter"], cx))
    }
}

impl Render for EventForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let alarm = self.base.kind == EventKind::Alarm;
        let series = self.path.is_some() && self.base.repeat.is_some();
        let form_error = self.error.filter(|(field, _)| *field == Field::Form);
        let body = v_flex()
            .p(zoomed(cx, SPACE_5))
            .gap(zoomed(cx, SPACE_4))
            .when(series, |body| body.child(self.render_series(alarm, cx)))
            .child(
                v_flex()
                    .gap(zoomed(cx, SPACE_1P5))
                    .child(self.label("calendar.dialog.name", cx))
                    .child(self.text_field(&self.title, cx)),
            )
            .child(self.render_when(alarm, cx))
            .child(self.render_repeat(cx))
            .when_some(self.frequency, |body, frequency| {
                body.child(self.render_interval(frequency, cx))
            })
            .child(self.render_reminders(cx))
            .when_some(form_error, |body, (field, key)| {
                body.child(field_error(key, field.selector(), cx))
            });
        v_flex()
            .line_height(relative(1.4))
            .child(self.render_header(cx))
            .child(body)
            .child(self.render_footer(cx))
    }
}
