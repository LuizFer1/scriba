//! Diálogo de evento e as mudanças em notas de evento: criar, editar a série
//! e abrir a nota.

use crate::theme::metrics::TextCaption as _;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::calendar::Date as PickerDate;
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::date_picker::{DatePicker, DatePickerState};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use jiff::civil::Date;
use scriba_core::time::events::{Event, EventKind, Frequency};
use scriba_core::vault::VaultPath;

use super::alarms::{create_event_note, file_name};
use super::calendar_model::{FormError, FormValues, hour24};
use super::{Services, host, notice};
use crate::i18n::t;
use crate::workspace::Workspace;

const FREQUENCIES: [(Option<Frequency>, &str); 5] = [
    (None, "calendar.dialog.repeat.none"),
    (Some(Frequency::Daily), "calendar.dialog.repeat.daily"),
    (Some(Frequency::Weekly), "calendar.dialog.repeat.weekly"),
    (Some(Frequency::Monthly), "calendar.dialog.repeat.monthly"),
    (Some(Frequency::Yearly), "calendar.dialog.repeat.yearly"),
];

/// Muda a nota de um evento a partir do texto atual dela (aba ou arquivo).
/// `change` recebe o evento como está agora. Erros são chaves de `locales/`.
pub fn change_event(
    workspace: &mut Workspace,
    path: &VaultPath,
    change: impl FnOnce(&Event) -> Option<Event>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), &'static str> {
    let mut outcome = Err("calendar.error.unreadable");
    let mut written = None;
    workspace
        .edit_note(
            path,
            |source| {
                let Ok(Some(current)) = Event::from_note(source) else {
                    return source.to_owned();
                };
                match change(&current) {
                    Some(next) => {
                        outcome = Ok(());
                        let text = next.apply_to(source);
                        written = Some(text.clone());
                        text
                    }
                    None => {
                        outcome = Err("calendar.error.invalid");
                        source.to_owned()
                    }
                }
            },
            window,
            cx,
        )
        .map_err(|_| "calendar.error.write")?;
    if let Some(text) = written {
        // No salvamento manual o arquivo não muda ainda; as vistas, sim.
        let scan = cx.global::<Services>().scan.clone();
        scan.update(cx, |scan, cx| scan.put(path, &text, cx));
    }
    outcome
}

/// O que o diálogo edita.
pub enum Target {
    /// Um evento que ainda não tem nota.
    New(Event),
    Existing(VaultPath),
}

pub struct EventForm {
    path: Option<VaultPath>,
    base: Event,
    /// Como o formulário foi aberto; `None` num evento novo.
    initial: Option<FormValues>,
    title: Entity<InputState>,
    start_date: Entity<DatePickerState>,
    start_time: Entity<InputState>,
    end_date: Entity<DatePickerState>,
    end_time: Entity<InputState>,
    all_day: bool,
    frequency: Option<Frequency>,
    interval: Entity<InputState>,
    until: Entity<DatePickerState>,
    reminders: Entity<InputState>,
    error: Option<(Field, &'static str)>,
}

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

/// A mensagem de erro de um campo: ícone e texto em danger.
pub fn field_error(key: &str, selector: &'static str, cx: &App) -> Div {
    let danger = cx.theme().danger;
    h_flex()
        .debug_selector(move || selector.to_owned())
        .gap_1()
        .items_center()
        .text_color(danger)
        .child(Icon::new(IconName::TriangleAlert).small())
        .child(div().text_caption().child(t(key)))
}

/// A borda danger de um campo com erro.
pub fn invalid_border(field: Div, invalid: bool, cx: &App) -> Div {
    field.when(invalid, |field| {
        field
            .border_1()
            .border_color(cx.theme().danger)
            .rounded_md()
    })
}

fn picked(state: &Entity<DatePickerState>, cx: &App) -> Option<Date> {
    match state.read(cx).date() {
        PickerDate::Single(date) | PickerDate::Range(date, _) => date.map(host::from_picker),
    }
}

fn picker(date: Option<Date>, window: &mut Window, cx: &mut App) -> Entity<DatePickerState> {
    let state = cx.new(|cx| DatePickerState::new(window, cx).date_format("%Y-%m-%d"));
    state.update(cx, |state, cx| {
        let date = PickerDate::Single(date.map(host::to_picker));
        state.set_date(date, window, cx)
    });
    state
}

fn input(
    value: &str,
    placeholder: &'static str,
    window: &mut Window,
    cx: &mut App,
) -> Entity<InputState> {
    let state = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
    let value = value.to_owned();
    state.update(cx, |input, cx| input.set_value(value, window, cx));
    state
}

impl EventForm {
    fn new(
        path: Option<VaultPath>,
        base: Event,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let hour24 = hour24(host::setting(cx, "time_format").as_ref());
        let values = FormValues::of(&base, hour24);
        let name = path.as_ref().map_or("", |path| path.stem()).to_owned();
        let title =
            cx.new(|cx| InputState::new(window, cx).placeholder(t("calendar.default_name")));
        title.update(cx, |input, cx| {
            input.set_value(name, window, cx);
            input.focus(window, cx);
        });
        let example = if hour24 { "HH:MM" } else { "H:MM AM" };
        Self {
            title,
            start_date: picker(values.start_date, window, cx),
            start_time: input(&values.start_time, example, window, cx),
            end_date: picker(values.end_date, window, cx),
            end_time: input(&values.end_time, example, window, cx),
            all_day: values.all_day,
            frequency: values.frequency,
            interval: input(&values.interval, "1", window, cx),
            until: picker(values.until, window, cx),
            reminders: input(&values.reminders, "10, 60", window, cx),
            error: None,
            initial: path.is_some().then_some(values),
            path,
            base,
        }
    }

    fn values(&self, cx: &App) -> FormValues {
        let text = |state: &Entity<InputState>| state.read(cx).value().to_string();
        FormValues {
            start_date: picked(&self.start_date, cx),
            start_time: text(&self.start_time),
            end_date: picked(&self.end_date, cx),
            end_time: text(&self.end_time),
            all_day: self.all_day,
            frequency: self.frequency,
            interval: text(&self.interval),
            until: picked(&self.until, cx),
            reminders: text(&self.reminders),
        }
    }

    pub fn error(&self) -> Option<&'static str> {
        self.error.map(|(_, key)| key)
    }

    /// Apaga a data de início, como o seletor faz ao limpar.
    pub fn clear_start_date(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let none = PickerDate::Single(None);
        self.start_date
            .update(cx, |state, cx| state.set_date(none, window, cx));
    }

    fn fail(&mut self, field: Field, key: &'static str, cx: &mut Context<Self>) -> bool {
        self.error = Some((field, key));
        cx.notify();
        false
    }

    /// Grava o evento. `false` mantém o diálogo aberto com o erro.
    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let values = self.values(cx);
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
}

impl Render for EventForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let alarm = self.base.kind == EventKind::Alarm;
        let label = |key: &str| div().text_caption().text_color(muted).child(t(key));
        // O campo com a borda e a mensagem do erro dele embaixo.
        let under = |field: Field, content: Div| {
            let failure = self.error.filter(|(at, _)| *at == field);
            v_flex()
                .gap_1()
                .child(invalid_border(content, failure.is_some(), cx))
                .when_some(failure, |column, (at, key)| {
                    column.child(field_error(key, at.selector(), cx))
                })
        };
        let when = |key: &str,
                    field: Field,
                    selector: &'static str,
                    date: &Entity<DatePickerState>,
                    time: Option<&Entity<InputState>>| {
            let row = h_flex()
                .gap_2()
                .child(div().flex_1().child(DatePicker::new(date).small()))
                .when_some(time, |row, time| {
                    row.child(
                        div()
                            .debug_selector(move || selector.to_owned())
                            .w(px(80.))
                            .child(Input::new(time).small()),
                    )
                });
            v_flex().gap_1().child(label(key)).child(under(field, row))
        };
        let frequencies = FREQUENCIES.iter().enumerate().fold(
            TabBar::new("event-repeat")
                .segmented()
                .xsmall()
                .selected_index(
                    FREQUENCIES
                        .iter()
                        .position(|(frequency, _)| *frequency == self.frequency)
                        .unwrap_or(0),
                )
                .on_click(cx.listener(|this, index: &usize, _, cx| {
                    if let Some((frequency, _)) = FREQUENCIES.get(*index) {
                        this.frequency = *frequency;
                        cx.notify();
                    }
                })),
            |bar, (index, (_, key))| {
                bar.child(
                    Tab::new()
                        .debug_selector(move || format!("event-repeat-{index}"))
                        .label(t(key)),
                )
            },
        );
        let series = self.path.is_some() && self.base.repeat.is_some();
        v_flex()
            .gap_3()
            .when(series, |form| {
                form.child(
                    div()
                        .debug_selector(move || {
                            if alarm {
                                "event-series-alarm"
                            } else {
                                "event-series"
                            }
                            .to_owned()
                        })
                        .text_caption()
                        .text_color(cx.theme().warning)
                        .child(t(if alarm {
                            "calendar.dialog.series.alarm"
                        } else {
                            "calendar.dialog.series"
                        })),
                )
            })
            .child(
                v_flex()
                    .gap_1()
                    .child(label("calendar.dialog.name"))
                    .child(Input::new(&self.title).small()),
            )
            .when(!alarm, |form| {
                form.child(
                    div().debug_selector(|| "event-all-day".to_owned()).child(
                        Checkbox::new("event-all-day")
                            .label(t("calendar.dialog.all_day"))
                            .checked(self.all_day)
                            .on_click(cx.listener(|this, checked: &bool, _, cx| {
                                this.all_day = *checked;
                                cx.notify();
                            })),
                    ),
                )
            })
            .child(
                h_flex()
                    .gap_3()
                    .items_start()
                    .child(div().flex_1().child(when(
                        "calendar.dialog.start",
                        Field::Start,
                        "event-start-time",
                        &self.start_date,
                        (!self.all_day || alarm).then_some(&self.start_time),
                    )))
                    .when(!alarm, |row| {
                        row.child(div().flex_1().child(when(
                            "calendar.dialog.end",
                            Field::End,
                            "event-end-time",
                            &self.end_date,
                            (!self.all_day).then_some(&self.end_time),
                        )))
                    }),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(label("calendar.dialog.repeat"))
                    .child(frequencies),
            )
            .when(self.frequency.is_some(), |form| {
                form.child(under(
                    Field::Repeat,
                    h_flex()
                        .gap_2()
                        .child(
                            v_flex()
                                .gap_1()
                                .w(px(90.))
                                .child(label("calendar.dialog.interval"))
                                .child(Input::new(&self.interval).small()),
                        )
                        .child(
                            v_flex()
                                .gap_1()
                                .flex_1()
                                .child(label("calendar.dialog.until"))
                                .child(DatePicker::new(&self.until).small().cleanable(true)),
                        ),
                ))
            })
            .child(
                v_flex()
                    .gap_1()
                    .child(label("calendar.dialog.reminder"))
                    .child(under(
                        Field::Reminders,
                        div().child(Input::new(&self.reminders).small()),
                    )),
            )
            .when_some(
                self.error.filter(|(field, _)| *field == Field::Form),
                |form, (field, key)| form.child(field_error(key, field.selector(), cx)),
            )
    }
}

/// Abre o diálogo. Devolve o formulário, para quem quiser observá-lo.
pub fn open_event_dialog(
    target: Target,
    window: &mut Window,
    cx: &mut App,
) -> Option<Entity<EventForm>> {
    let workspace = host::workspace(cx)?.upgrade()?;
    let (path, base) = match target {
        Target::New(event) => (None, event),
        Target::Existing(path) => {
            let read = workspace.read(cx).read_note(&path, cx);
            let event = read.ok().and_then(|text| Event::from_note(&text).ok()?);
            let Some(event) = event else {
                notice(window, cx, "calendar.error.unreadable");
                workspace.update(cx, |workspace, cx| {
                    workspace.open_at(&path, None, window, cx);
                });
                return None;
            };
            (Some(path), event)
        }
    };
    let title = match (&path, base.kind) {
        (None, _) => "calendar.dialog.new",
        (Some(_), EventKind::Event) => "calendar.dialog.edit",
        (Some(_), EventKind::Alarm) => "calendar.dialog.edit_alarm",
    };
    let form = cx.new(|cx| EventForm::new(path.clone(), base, window, cx));
    let shown = form.clone();
    window.open_dialog(cx, move |dialog, _, _| {
        let form = shown.clone();
        let submit = {
            let form = shown.clone();
            move |window: &mut Window, cx: &mut App| {
                form.update(cx, |form, cx| form.submit(window, cx))
            }
        };
        let click = submit.clone();
        let button = |id: &'static str, key: &str| Button::new(id).label(t(key));
        let mut footer = DialogFooter::new();
        if let Some(path) = path.clone() {
            let workspace = workspace.downgrade();
            let (delete_path, delete_workspace) = (path.clone(), workspace.clone());
            footer = footer
                .child(
                    button("event-delete", "calendar.dialog.delete")
                        .ghost()
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            // O shell confirma e manda para a lixeira.
                            delete_workspace
                                .update(cx, |workspace, cx| {
                                    workspace.confirm_delete(delete_path.clone(), false, window, cx)
                                })
                                .ok();
                        }),
                )
                .child(
                    button("event-open", "calendar.dialog.open_note")
                        .ghost()
                        .on_click(move |_, window, cx| {
                            window.close_dialog(cx);
                            workspace
                                .update(cx, |workspace, cx| {
                                    workspace.open_at(&path, None, window, cx)
                                })
                                .ok();
                        }),
                );
        }
        let save = if path.is_some() {
            "calendar.dialog.save"
        } else {
            "calendar.dialog.create"
        };
        footer = footer
            .child(
                button("event-cancel", "tasks.cancel")
                    .on_click(|_, window, cx| window.close_dialog(cx)),
            )
            .child(
                button("event-save", save)
                    .primary()
                    .on_click(move |_, window, cx| {
                        if click(window, cx) {
                            window.close_dialog(cx);
                        }
                    }),
            );
        dialog
            .title(t(title))
            .w(px(520.))
            .content(move |content, _, _| content.child(form.clone()))
            .footer(footer)
            .on_ok(move |_, window, cx| submit(window, cx))
    });
    Some(form)
}
