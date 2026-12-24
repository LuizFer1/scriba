//! Parte pura do calendário: horários, encaixe, colunas de itens que se
//! sobrepõem, as mudanças de um evento arrastado e o formulário dele.

use jiff::ToSpan as _;
use jiff::civil::{Date, DateTime, Time};
use scriba_core::dates::When;
use scriba_features::time::calendar::WeekStart;
use scriba_features::time::events::{Event, EventKind, Frequency, Repeat};
use serde_json::Value;

/// De quantos em quantos minutos se arrasta.
pub const SNAP: i32 = 15;
pub const DAY_MINUTES: i32 = 24 * 60;
/// Duração mostrada de um evento sem fim, e a de um criado por clique.
pub const DEFAULT_LENGTH: i32 = 60;
const MAX_INTERVAL: u32 = 10_000;

/// A configuração `week_start`: `monday` (padrão) ou `sunday`.
pub fn week_start(setting: Option<&Value>) -> WeekStart {
    match setting.and_then(Value::as_str) {
        Some("sunday") => WeekStart::Sunday,
        _ => WeekStart::Monday,
    }
}

/// A configuração `time_format`: `24h` (padrão) ou `12h`.
pub fn hour24(setting: Option<&Value>) -> bool {
    setting.and_then(Value::as_str) != Some("12h")
}

pub fn snap(minutes: i32) -> i32 {
    (minutes + SNAP / 2).div_euclid(SNAP) * SNAP
}

pub fn minute_of(time: Time) -> i32 {
    i32::from(time.hour()) * 60 + i32::from(time.minute())
}

/// A hora `minute` minutos depois da meia-noite, presa ao mesmo dia.
pub fn time_at(minute: i32) -> Time {
    let minute = minute.clamp(0, DAY_MINUTES - 1);
    Time::new((minute / 60) as i8, (minute % 60) as i8, 0, 0).unwrap_or(Time::midnight())
}

pub fn format_time(time: Time, hour24: bool) -> String {
    let (hour, minute) = (time.hour(), time.minute());
    if hour24 {
        return format!("{hour:02}:{minute:02}");
    }
    let half = if hour < 12 { "AM" } else { "PM" };
    let hour = match hour % 12 {
        0 => 12,
        hour => hour,
    };
    format!("{hour}:{minute:02} {half}")
}

/// `14:05`, `9`, `9h30`, `2:05 pm`.
pub fn parse_time(text: &str) -> Option<Time> {
    let text = text.trim().to_ascii_lowercase();
    let (clock, half) = if let Some(head) = text.strip_suffix("pm") {
        (head.trim_end(), Some(12))
    } else if let Some(head) = text.strip_suffix("am") {
        (head.trim_end(), Some(0))
    } else {
        (text.as_str(), None)
    };
    let (hour, minute) = match clock.split_once([':', 'h']) {
        Some((hour, "")) => (hour, "0"),
        Some((hour, minute)) => (hour, minute),
        None => (clock, "0"),
    };
    let digits = |part: &str| {
        (!part.is_empty() && part.len() <= 2 && part.bytes().all(|b| b.is_ascii_digit()))
            .then(|| part.parse::<i8>().ok())
            .flatten()
    };
    let (mut hour, minute) = (digits(hour)?, digits(minute)?);
    if let Some(offset) = half {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + offset;
    }
    Time::new(hour, minute, 0, 0).ok()
}

/// Para cada intervalo, a coluna dele e quantas há no grupo que se encosta.
pub fn columns(spans: &[(i32, i32)]) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by_key(|&i| (spans[i].0, -spans[i].1, i));
    let mut out = vec![(0, 1); spans.len()];
    // O grupo atual: membros, o fim de cada coluna e o fim do grupo.
    let mut members: Vec<usize> = Vec::new();
    let mut ends: Vec<i32> = Vec::new();
    let mut group_end = i32::MIN;
    for i in order {
        let (start, end) = spans[i];
        if start >= group_end {
            for member in members.drain(..) {
                out[member].1 = ends.len();
            }
            ends.clear();
        }
        let column = match ends.iter().position(|&free| free <= start) {
            Some(column) => {
                ends[column] = end;
                column
            }
            None => {
                ends.push(end);
                ends.len() - 1
            }
        };
        out[i].0 = column;
        members.push(i);
        group_end = group_end.max(end);
    }
    for member in members {
        out[member].1 = ends.len();
    }
    out
}

fn shift_date(date: Date, days: i32) -> Option<Date> {
    date.checked_add(i64::from(days).days()).ok()
}

fn shift(when: When, days: i32, minutes: i32) -> Option<When> {
    match when {
        When::Date(date) => shift_date(date, days).map(When::Date),
        When::DateTime(at) => {
            let total = i64::from(days) * i64::from(DAY_MINUTES) + i64::from(minutes);
            at.checked_add(total.minutes()).ok().map(When::DateTime)
        }
    }
}

/// O evento (a série, se ele se repete) deslocado. Em dia inteiro os minutos
/// não contam.
pub fn move_event(event: &Event, days: i32, minutes: i32) -> Option<Event> {
    let minutes = if event.is_all_day() { 0 } else { minutes };
    let mut moved = event.clone();
    moved.start = shift(event.start, days, minutes)?;
    moved.end = match event.end {
        Some(end) => Some(shift(end, days, minutes)?),
        None => None,
    };
    if let Some(repeat) = &mut moved.repeat
        && let Some(until) = repeat.until
    {
        // Sem isto, adiar a série comeria as últimas ocorrências.
        let by = event
            .start
            .date()
            .until(moved.start.date())
            .ok()?
            .get_days();
        repeat.until = Some(shift_date(until, by)?);
    }
    Some(moved)
}

/// Muda o começo e/ou o fim de um evento com hora, sem deixá-lo menor que
/// [`SNAP`]. `None` se o evento não tem duração a mudar.
pub fn resize_event(event: &Event, start_delta: i32, end_delta: i32) -> Option<Event> {
    if event.kind != EventKind::Event || event.is_all_day() {
        return None;
    }
    let When::DateTime(start) = event.start else {
        return None;
    };
    let end = match event.end {
        Some(When::DateTime(end)) => end,
        _ => start
            .checked_add(i64::from(DEFAULT_LENGTH).minutes())
            .ok()?,
    };
    let add = |at: DateTime, minutes: i32| at.checked_add(i64::from(minutes).minutes()).ok();
    let mut new_start = add(start, start_delta)?;
    let mut new_end = add(end, end_delta)?;
    if new_end < add(new_start, SNAP)? {
        // A borda que se moveu é a que para.
        if start_delta != 0 {
            new_start = add(new_end, -SNAP)?;
        } else {
            new_end = add(new_start, SNAP)?;
        }
    }
    let mut resized = event.clone();
    resized.start = When::DateTime(new_start);
    // Sem fim e sem mexer nele, continua sem fim.
    resized.end = (event.end.is_some() || end_delta != 0 || start_delta != 0)
        .then_some(When::DateTime(new_end));
    Some(resized)
}

/// O que o diálogo mostra de um evento. As horas são texto, como digitadas.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormValues {
    pub start_date: Option<Date>,
    pub start_time: String,
    pub end_date: Option<Date>,
    pub end_time: String,
    pub all_day: bool,
    pub frequency: Option<Frequency>,
    pub interval: String,
    pub until: Option<Date>,
    /// Minutos antes, separados por vírgula.
    pub reminders: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormError {
    StartDate,
    StartTime,
    EndTime,
    EndBeforeStart,
    Interval,
    Until,
    Reminder,
}

impl FormError {
    /// Chave da mensagem em `locales/`.
    pub fn key(self) -> &'static str {
        match self {
            Self::StartDate => "calendar.form.error.start_date",
            Self::StartTime => "calendar.form.error.start_time",
            Self::EndTime => "calendar.form.error.end_time",
            Self::EndBeforeStart => "calendar.form.error.order",
            Self::Interval => "calendar.form.error.interval",
            Self::Until => "calendar.form.error.until",
            Self::Reminder => "calendar.form.error.reminder",
        }
    }
}

impl FormValues {
    pub fn of(event: &Event, hour24: bool) -> Self {
        let all_day = event.is_all_day();
        let clock = |when: When| match when {
            When::DateTime(at) if !all_day => format_time(at.time(), hour24),
            _ => String::new(),
        };
        Self {
            start_date: Some(event.start.date()),
            start_time: clock(event.start),
            end_date: Some(event.end.unwrap_or(event.start).date()),
            end_time: event.end.map(clock).unwrap_or_default(),
            all_day,
            frequency: event.repeat.map(|repeat| repeat.frequency),
            interval: event
                .repeat
                .map_or_else(String::new, |repeat| repeat.interval.to_string()),
            until: event.repeat.and_then(|repeat| repeat.until),
            reminders: event
                .reminders
                .iter()
                .map(u32::to_string)
                .collect::<Vec<_>>()
                .join(", "),
        }
    }

    fn when_changed(&self, other: &Self) -> bool {
        (
            self.start_date,
            &self.start_time,
            self.end_date,
            &self.end_time,
            self.all_day,
        ) != (
            other.start_date,
            &other.start_time,
            other.end_date,
            &other.end_time,
            other.all_day,
        )
    }

    fn set_when(&self, event: &mut Event) -> Result<(), FormError> {
        let start = self.start_date.ok_or(FormError::StartDate)?;
        event.all_day = false;
        if event.kind == EventKind::Alarm {
            let time = parse_time(&self.start_time).ok_or(FormError::StartTime)?;
            event.start = When::DateTime(start.to_datetime(time));
            event.end = None;
            return Ok(());
        }
        let end_date = self.end_date.unwrap_or(start);
        if self.all_day {
            if end_date < start {
                return Err(FormError::EndBeforeStart);
            }
            event.start = When::Date(start);
            event.end = (end_date > start).then_some(When::Date(end_date));
            return Ok(());
        }
        let start_time = parse_time(&self.start_time).ok_or(FormError::StartTime)?;
        let begin = start.to_datetime(start_time);
        event.start = When::DateTime(begin);
        event.end = if self.end_time.trim().is_empty() {
            if end_date != start {
                return Err(FormError::EndTime);
            }
            None
        } else {
            let time = parse_time(&self.end_time).ok_or(FormError::EndTime)?;
            let end = end_date.to_datetime(time);
            if end < begin {
                return Err(FormError::EndBeforeStart);
            }
            Some(When::DateTime(end))
        };
        Ok(())
    }

    /// O evento que o formulário descreve. Com `initial` (o formulário como
    /// foi aberto), só os grupos que mudaram são trocados em `base`, para não
    /// reescrever o que o usuário não tocou.
    pub fn build(&self, base: &Event, initial: Option<&Self>) -> Result<Event, FormError> {
        let mut event = base.clone();
        if initial.is_none_or(|initial| self.when_changed(initial)) {
            self.set_when(&mut event)?;
        }
        let repeat_changed = initial.is_none_or(|initial| {
            (self.frequency, &self.interval, self.until)
                != (initial.frequency, &initial.interval, initial.until)
        });
        if repeat_changed {
            event.repeat = match self.frequency {
                None => None,
                Some(frequency) => {
                    let interval = match self.interval.trim() {
                        "" => 1,
                        text => text
                            .parse()
                            .ok()
                            .filter(|n| (1..=MAX_INTERVAL).contains(n))
                            .ok_or(FormError::Interval)?,
                    };
                    if self.until.is_some_and(|until| until < event.start.date()) {
                        return Err(FormError::Until);
                    }
                    Some(Repeat {
                        frequency,
                        interval,
                        until: self.until,
                    })
                }
            };
        }
        if initial.is_none_or(|initial| self.reminders != initial.reminders) {
            event.reminders = self
                .reminders
                .split([',', ';', ' '])
                .filter(|part| !part.is_empty())
                .map(|part| part.parse().map_err(|_| FormError::Reminder))
                .collect::<Result<_, _>>()?;
        }
        Ok(event)
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::{date, time};

    use super::*;

    fn timed(start: &str, end: Option<&str>) -> Event {
        let mut event = Event::new(When::parse(start).unwrap());
        event.end = end.map(|end| When::parse(end).unwrap());
        event
    }

    fn text(when: Option<When>) -> String {
        when.map(|when| when.to_string()).unwrap_or_default()
    }

    #[test]
    fn settings_have_safe_defaults() {
        assert_eq!(week_start(None), WeekStart::Monday);
        assert_eq!(week_start(Some(&"sunday".into())), WeekStart::Sunday);
        assert_eq!(week_start(Some(&3.into())), WeekStart::Monday);
        assert!(hour24(None));
        assert!(!hour24(Some(&"12h".into())));
        assert!(hour24(Some(&true.into())));
    }

    #[test]
    fn times_snap_format_and_parse() {
        assert_eq!(snap(0), 0);
        assert_eq!(snap(7), 0);
        assert_eq!(snap(8), 15);
        assert_eq!(snap(-8), -15);
        assert_eq!(format_time(time(0, 5, 0, 0), true), "00:05");
        assert_eq!(format_time(time(0, 5, 0, 0), false), "12:05 AM");
        assert_eq!(format_time(time(14, 0, 0, 0), false), "2:00 PM");
        for (typed, hour, minute) in [
            ("14:05", 14, 5),
            ("9", 9, 0),
            ("9h30", 9, 30),
            ("9h", 9, 0),
            (" 2:05 PM ", 14, 5),
            ("12am", 0, 0),
        ] {
            assert_eq!(parse_time(typed), Some(time(hour, minute, 0, 0)), "{typed}");
        }
        for wrong in ["", "25:00", "9:75", "13pm", "-1", "9:5:1", "amanhã"] {
            assert_eq!(parse_time(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn overlapping_items_share_the_width() {
        // Dois que se cruzam, um que cabe depois do primeiro e um solto.
        let spans = [(600, 660), (630, 720), (660, 690), (800, 830)];
        assert_eq!(columns(&spans), [(0, 2), (1, 2), (0, 2), (0, 1)]);
        assert_eq!(columns(&[]), []);
        // Encostar não é sobrepor.
        assert_eq!(columns(&[(0, 60), (60, 120)]), [(0, 1), (0, 1)]);
    }

    #[test]
    fn moving_shifts_both_ends_and_the_last_date_of_a_series() {
        let mut event = timed("2026-03-12T23:30", Some("2026-03-13T00:30"));
        event.repeat = Repeat::parse("every week until 2026-04-01");
        let moved = move_event(&event, 1, 45).unwrap();
        assert_eq!(moved.start.to_string(), "2026-03-14T00:15");
        assert_eq!(text(moved.end), "2026-03-14T01:15");
        assert_eq!(moved.repeat.unwrap().until, Some(date(2026, 4, 3)));

        let all_day = timed("2026-03-12", Some("2026-03-14"));
        let moved = move_event(&all_day, -2, 600).unwrap();
        assert_eq!(moved.start.to_string(), "2026-03-10");
        assert_eq!(text(moved.end), "2026-03-12");
    }

    #[test]
    fn resizing_never_inverts_an_event() {
        let event = timed("2026-03-12T10:00", Some("2026-03-12T11:00"));
        let longer = resize_event(&event, 0, 30).unwrap();
        assert_eq!(text(longer.end), "2026-03-12T11:30");
        let squashed = resize_event(&event, 0, -600).unwrap();
        assert_eq!(text(squashed.end), "2026-03-12T10:15");
        let late = resize_event(&event, 600, 0).unwrap();
        assert_eq!(late.start.to_string(), "2026-03-12T10:45");
        // Sem fim, a duração mostrada passa a valer quando se puxa a borda.
        let open = timed("2026-03-12T10:00", None);
        assert_eq!(
            text(resize_event(&open, 0, 15).unwrap().end),
            "2026-03-12T11:15"
        );
        assert_eq!(resize_event(&timed("2026-03-12", None), 0, 15), None);
    }

    #[test]
    fn an_untouched_form_changes_nothing() {
        let note = "---\ntype: event\nstart: 2026-03-12 10:00\nrepeat: weekly\n\
                    reminder: [10]\nextra: 1\n---\ncorpo\n";
        let event = Event::from_note(note).unwrap().unwrap();
        let form = FormValues::of(&event, false);
        let built = form.build(&event, Some(&form)).unwrap();
        assert_eq!(built, event);
        assert_eq!(built.apply_to(note), note);
    }

    #[test]
    fn only_the_changed_group_is_rewritten() {
        let note = "---\ntype: event\nstart: 2026-03-12 10:00\nrepeat: weekly\n---\n";
        let event = Event::from_note(note).unwrap().unwrap();
        let initial = FormValues::of(&event, true);
        let mut form = initial.clone();
        form.reminders = "10, 60".into();
        let text = form.build(&event, Some(&initial)).unwrap().apply_to(note);
        assert_eq!(
            text,
            "---\ntype: event\nstart: 2026-03-12 10:00\nrepeat: weekly\nreminder: [10, 60]\n---\n"
        );
    }

    #[test]
    fn a_new_event_is_built_from_every_field() {
        let base = Event::new(When::Date(date(2026, 3, 12)));
        let mut form = FormValues {
            start_date: Some(date(2026, 3, 12)),
            start_time: "9:00".into(),
            end_time: "10:30".into(),
            frequency: Some(Frequency::Weekly),
            interval: "2".into(),
            until: Some(date(2026, 4, 30)),
            reminders: "15".into(),
            ..FormValues::default()
        };
        let event = form.build(&base, None).unwrap();
        assert_eq!(event.start.to_string(), "2026-03-12T09:00");
        assert_eq!(text(event.end), "2026-03-12T10:30");
        assert_eq!(event.reminders, [15]);
        assert_eq!(event.repeat.unwrap().interval, 2);

        form.all_day = true;
        form.end_date = Some(date(2026, 3, 14));
        let event = form.build(&base, None).unwrap();
        assert_eq!(event.start.to_string(), "2026-03-12");
        assert_eq!(text(event.end), "2026-03-14");
    }

    #[test]
    fn bad_input_is_refused_with_the_field() {
        let base = Event::new(When::Date(date(2026, 3, 12)));
        let good = FormValues {
            start_date: Some(date(2026, 3, 12)),
            start_time: "10:00".into(),
            ..FormValues::default()
        };
        let error = |change: fn(&mut FormValues)| {
            let mut form = good.clone();
            change(&mut form);
            form.build(&base, None).unwrap_err()
        };
        assert_eq!(error(|f| f.start_date = None), FormError::StartDate);
        assert_eq!(error(|f| f.start_time.clear()), FormError::StartTime);
        assert_eq!(error(|f| f.end_time = "x".into()), FormError::EndTime);
        assert_eq!(
            error(|f| f.end_time = "9:00".into()),
            FormError::EndBeforeStart
        );
        assert_eq!(
            error(|f| f.end_date = Some(date(2026, 3, 13))),
            FormError::EndTime
        );
        assert_eq!(
            error(|f| {
                f.frequency = Some(Frequency::Daily);
                f.interval = "0".into();
            }),
            FormError::Interval
        );
        assert_eq!(
            error(|f| {
                f.frequency = Some(Frequency::Daily);
                f.until = Some(date(2026, 3, 1));
            }),
            FormError::Until
        );
        assert_eq!(error(|f| f.reminders = "dez".into()), FormError::Reminder);
    }
}
