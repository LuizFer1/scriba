//! Alarmes (D18, D46): o que vence agora, o que venceu com o app fechado,
//! soneca, dispensa e o próximo instante em que acordar.
//!
//! A interface guarda [`AlarmState`] fora do vault, chama
//! [`AlarmState::check`] ao abrir e ao acordar, mostra
//! [`AlarmState::pending`] e dorme até [`AlarmState::next_wake`].
//!
//! # Regras
//!
//! - Um disparo vale de `last_checked` até agora. Com atraso de até
//!   [`GRACE_SECONDS`] é "vencido agora"; com mais, é "perdido".
//! - Disparos perdidos de uma mesma fonte e antecedência viram um só (o mais
//!   recente), com a contagem dos anteriores em `earlier_missed`.
//! - Um aviso fica pendente, inclusive entre reinícios, até ser dispensado.
//! - Na primeira execução (`last_checked` vazio) o passado não é avisado.
//! - Um aviso que chega atrasado (a nota veio pela sincronização depois da hora
//!   dele) é "perdido", se for de até 7 dias atrás. Chegou quem a agenda não
//!   previa na conferência anterior: uma fonte nova, que não seja outra apenas
//!   renomeada, ou uma sem repetição que mudou de hora.
//! - Se o relógio voltar, o que já foi disparado nos últimos 7 dias não se
//!   repete.

use std::collections::HashSet;

use jiff::civil::{Date, DateTime};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, Zoned};

use super::TimeError;
use super::events::{Event, EventKind};
use super::state::{escape, unescape};

/// Atraso ainda considerado "agora".
pub const GRACE_SECONDS: i64 = 120;
const KEEP_HANDLED_SECONDS: i64 = 7 * 24 * 3600;
const MAX_PER_SOURCE: usize = 100_000;
const HEADER: &str = "scriba-alarms 1";

/// De onde vêm os avisos.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// `id` é o caminho da nota.
    Event { id: String, event: Event },
    /// `at` é a data e hora de referência da tarefa. Sem `minutes_before`,
    /// avisa na hora.
    Task {
        id: String,
        at: DateTime,
        minutes_before: Vec<u32>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceKind {
    Event,
    Alarm,
    Task,
}

impl SourceKind {
    const ALL: [(Self, &str); 3] = [
        (Self::Event, "event"),
        (Self::Alarm, "alarm"),
        (Self::Task, "task"),
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Event => "event",
            Self::Alarm => "alarm",
            Self::Task => "task",
        }
    }
}

/// Identifica um disparo mesmo que o fuso mude.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Key {
    pub source: String,
    /// Início da ocorrência, em data e hora de parede.
    pub occurrence: DateTime,
    pub minutes_before: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Firing {
    pub key: Key,
    pub kind: SourceKind,
    pub fire_at: Timestamp,
    /// Venceu com o app fechado ou suspenso.
    pub missed: bool,
    /// Disparos perdidos anteriores resumidos neste.
    pub earlier_missed: u32,
    /// Em soneca até este instante; a interface não mostra antes disso.
    pub snoozed_until: Option<Timestamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snooze {
    Five,
    Ten,
    Fifteen,
}

impl Snooze {
    pub fn minutes(self) -> i64 {
        match self {
            Self::Five => 5,
            Self::Ten => 10,
            Self::Fifteen => 15,
        }
    }
}

/// O que passou a pedir atenção nesta verificação.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Check {
    pub due: Vec<Firing>,
    pub missed: Vec<Firing>,
}

impl Check {
    fn push(&mut self, firing: Firing) {
        if firing.missed {
            self.missed.push(firing);
        } else {
            self.due.push(firing);
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Handled {
    key: Key,
    fire_at: Timestamp,
}

/// Um aviso que a agenda previa.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Known {
    id: String,
    minutes_before: u32,
    /// Hora e repetição, em texto.
    schedule: String,
    /// Última conferência em que apareceu.
    seen: Timestamp,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AlarmState {
    last_checked: Option<Timestamp>,
    pending: Vec<Firing>,
    handled: Vec<Handled>,
    /// `None` enquanto não houve conferência que registrasse a agenda (a
    /// primeira, ou a de um estado gravado antes disto).
    known: Option<Vec<Known>>,
}

impl Source {
    fn id(&self) -> &str {
        match self {
            Self::Event { id, .. } | Self::Task { id, .. } => id,
        }
    }

    fn kind(&self) -> SourceKind {
        match self {
            Self::Event { event, .. } if event.kind == EventKind::Alarm => SourceKind::Alarm,
            Self::Event { .. } => SourceKind::Event,
            Self::Task { .. } => SourceKind::Task,
        }
    }

    fn repeats(&self) -> bool {
        matches!(self, Self::Event { event, .. } if event.repeat.is_some())
    }

    /// Quando acontece, sem o nome: é o que sobrevive a renomear a nota.
    fn schedule(&self) -> String {
        match self {
            Self::Event { event, .. } => {
                let repeat = event.repeat.map(|r| r.to_string()).unwrap_or_default();
                format!("{} {} {repeat}", self.kind().name(), event.start)
            }
            Self::Task { at, .. } => format!("task {at}"),
        }
    }

    /// Antecedências em minutos, sem repetição.
    fn offsets(&self) -> Vec<u32> {
        let mut offsets = match self {
            Self::Event { event, .. } => {
                let mut offsets = event.reminders.clone();
                if event.kind == EventKind::Alarm {
                    offsets.push(0);
                }
                offsets
            }
            Self::Task { minutes_before, .. } if minutes_before.is_empty() => vec![0],
            Self::Task { minutes_before, .. } => minutes_before.clone(),
        };
        offsets.sort_unstable();
        offsets.dedup();
        offsets
    }

    /// Inícios de ocorrência em ordem, a partir de `from`.
    fn starts_from(&self, from: Date) -> Box<dyn Iterator<Item = DateTime> + '_> {
        match self {
            Self::Event { event, .. } => Box::new(
                event
                    .occurrences_from(from)
                    .map(|o| o.start)
                    .take(MAX_PER_SOURCE),
            ),
            Self::Task { at, .. } => Box::new((at.date() >= from).then_some(*at).into_iter()),
        }
    }

    /// Disparos de uma antecedência em ordem, a partir de perto de `after`.
    fn firings<'a>(
        &'a self,
        before: u32,
        after: Timestamp,
        tz: &'a TimeZone,
    ) -> impl Iterator<Item = Firing> + 'a {
        let lead = i64::from(before) * 60;
        let from = Timestamp::from_second(after.as_second().saturating_add(lead))
            .unwrap_or(after)
            .to_zoned(tz.clone())
            .date();
        let from = from.checked_sub(1.day()).unwrap_or(from);
        self.starts_from(from).filter_map(move |occurrence| {
            let start = occurrence.to_zoned(tz.clone()).ok()?.timestamp();
            Some(Firing {
                key: Key {
                    source: self.id().to_owned(),
                    occurrence,
                    minutes_before: before,
                },
                kind: self.kind(),
                fire_at: Timestamp::from_second(start.as_second() - lead).ok()?,
                missed: false,
                earlier_missed: 0,
                snoozed_until: None,
            })
        })
    }
}

fn is_late(now: Timestamp, then: Timestamp) -> bool {
    now.as_second() - then.as_second() > GRACE_SECONDS
}

impl AlarmState {
    pub fn last_checked(&self) -> Option<Timestamp> {
        self.last_checked
    }

    /// Avisos ainda não dispensados, inclusive os em soneca.
    pub fn pending(&self) -> &[Firing] {
        &self.pending
    }

    pub fn check(&mut self, sources: &[Source], now: &Zoned) -> Check {
        let tz = now.time_zone();
        let now = now.timestamp();
        let recent = Timestamp::from_second(now.as_second() - GRACE_SECONDS - 1).unwrap_or(now);
        // olha sempre os últimos minutos: alarme recém-criado para agora
        let lower = self.last_checked.map_or(recent, |last| last.min(recent));
        let mut check = Check::default();

        for firing in &mut self.pending {
            if let Some(until) = firing.snoozed_until
                && until <= now
            {
                firing.snoozed_until = None;
                firing.missed = is_late(now, until);
                check.push(firing.clone());
            }
        }

        let mut seen: HashSet<Key> = self
            .handled
            .iter()
            .map(|h| h.key.clone())
            .chain(self.pending.iter().map(|f| f.key.clone()))
            .collect();
        let present: HashSet<&str> = sources.iter().map(Source::id).collect();
        let late = Timestamp::from_second(now.as_second() - KEEP_HANDLED_SECONDS).unwrap_or(now);
        let mut fresh = Vec::new();
        let mut known = Vec::new();
        for source in sources {
            for before in source.offsets() {
                let entry = Known {
                    id: source.id().to_owned(),
                    minutes_before: before,
                    schedule: source.schedule(),
                    seen: now,
                };
                // Quem acabou de chegar pode trazer avisos já passados.
                let lower = if self.arrived(&entry, source.repeats(), &present) {
                    lower.min(late)
                } else {
                    lower
                };
                known.push(entry);
                let mut missed: Option<Firing> = None;
                for mut firing in source
                    .firings(before, lower, tz)
                    .take_while(|f| f.fire_at <= now)
                    .filter(|f| f.fire_at > lower)
                {
                    if !seen.insert(firing.key.clone()) {
                        continue;
                    }
                    if !is_late(now, firing.fire_at) {
                        fresh.push(firing);
                        continue;
                    }
                    firing.missed = true;
                    if let Some(older) = missed.take() {
                        firing.earlier_missed = older.earlier_missed + 1;
                        self.handled.push(Handled {
                            key: older.key,
                            fire_at: older.fire_at,
                        });
                    }
                    missed = Some(firing);
                }
                fresh.extend(missed);
            }
        }
        fresh.sort_by_key(|f| f.fire_at);
        for firing in fresh {
            self.pending.push(firing.clone());
            check.push(firing);
        }

        // Quem sumiu há pouco fica lembrado: um arquivo que vai e volta na
        // sincronização não é novidade.
        let listed: HashSet<(&str, u32)> = known
            .iter()
            .map(|k| (k.id.as_str(), k.minutes_before))
            .collect();
        let gone: Vec<Known> = self
            .known
            .take()
            .unwrap_or_default()
            .into_iter()
            .filter(|k| !listed.contains(&(k.id.as_str(), k.minutes_before)))
            .filter(|k| k.seen >= late)
            .collect();
        known.extend(gone);
        self.known = Some(known);
        self.last_checked = Some(now);
        let oldest = now.as_second() - KEEP_HANDLED_SECONDS;
        self.handled.retain(|h| h.fire_at.as_second() >= oldest);
        check
    }

    /// Se a agenda anterior não previa `entry`.
    fn arrived(&self, entry: &Known, repeats: bool, present: &HashSet<&str>) -> bool {
        let (Some(known), Some(_)) = (&self.known, self.last_checked) else {
            return false;
        };
        let same_offset = || {
            known
                .iter()
                .filter(|k| k.minutes_before == entry.minutes_before)
        };
        match same_offset().find(|k| k.id == entry.id) {
            // Mexer na hora de uma série não revive a semana que passou.
            Some(old) => !repeats && old.schedule != entry.schedule,
            None => !same_offset()
                .any(|k| k.schedule == entry.schedule && !present.contains(k.id.as_str())),
        }
    }

    /// `false` se o aviso não está pendente.
    pub fn snooze(&mut self, key: &Key, snooze: Snooze, now: &Zoned) -> bool {
        let Some(firing) = self.pending.iter_mut().find(|f| &f.key == key) else {
            return false;
        };
        let until = now.timestamp().as_second() + snooze.minutes() * 60;
        firing.snoozed_until = Timestamp::from_second(until).ok();
        true
    }

    /// `false` se o aviso não está pendente.
    pub fn dismiss(&mut self, key: &Key) -> bool {
        let Some(index) = self.pending.iter().position(|f| &f.key == key) else {
            return false;
        };
        let firing = self.pending.remove(index);
        self.handled.push(Handled {
            key: firing.key,
            fire_at: firing.fire_at,
        });
        true
    }

    /// Próximo instante em que [`AlarmState::check`] terá algo novo. Chame
    /// depois de `check`.
    pub fn next_wake(&self, sources: &[Source], now: &Zoned) -> Option<Timestamp> {
        let tz = now.time_zone();
        let now = now.timestamp();
        let snoozed = self
            .pending
            .iter()
            .filter_map(|f| f.snoozed_until)
            .map(|until| until.max(now));
        let upcoming = sources.iter().flat_map(|source| {
            source.offsets().into_iter().filter_map(move |before| {
                source
                    .firings(before, now, tz)
                    .map(|f| f.fire_at)
                    .find(|&at| at > now)
            })
        });
        snoozed.chain(upcoming).min()
    }

    pub fn to_text(&self) -> String {
        let mut out = format!("{HEADER}\n");
        if let Some(last) = self.last_checked {
            out.push_str(&format!("last-checked\t{last}\n"));
        }
        for f in &self.pending {
            let snoozed = f
                .snoozed_until
                .map_or_else(|| "-".to_owned(), |until| until.to_string());
            out.push_str(&format!(
                "pending\t{}\t{}\t{}\t{}\t{}\t{}\t{snoozed}\t{}\n",
                f.fire_at,
                f.key.occurrence,
                f.key.minutes_before,
                f.kind.name(),
                f.missed,
                f.earlier_missed,
                escape(&f.key.source),
            ));
        }
        if let Some(known) = &self.known {
            out.push_str("catalog\n");
            for k in known {
                out.push_str(&format!(
                    "known\t{}\t{}\t{}\t{}\n",
                    k.seen,
                    k.minutes_before,
                    k.schedule,
                    escape(&k.id),
                ));
            }
        }
        for h in &self.handled {
            out.push_str(&format!(
                "handled\t{}\t{}\t{}\t{}\n",
                h.fire_at,
                h.key.occurrence,
                h.key.minutes_before,
                escape(&h.key.source),
            ));
        }
        out
    }

    pub fn from_text(text: &str) -> Result<Self, TimeError> {
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err(TimeError::InvalidState);
        }
        let mut state = Self::default();
        for line in lines {
            state.read_line(line).ok_or(TimeError::InvalidState)?;
        }
        Ok(state)
    }

    fn read_line(&mut self, line: &str) -> Option<()> {
        let fields: Vec<&str> = line.split('\t').collect();
        let key = |occurrence: &str, before: &str, source: &str| {
            Some(Key {
                source: unescape(source),
                occurrence: occurrence.parse().ok()?,
                minutes_before: before.parse().ok()?,
            })
        };
        match fields[..] {
            [""] => {}
            ["last-checked", at] => self.last_checked = Some(at.parse().ok()?),
            [
                "pending",
                fire_at,
                occurrence,
                before,
                kind,
                missed,
                earlier,
                snoozed,
                source,
            ] => {
                self.pending.push(Firing {
                    key: key(occurrence, before, source)?,
                    kind: SourceKind::ALL.iter().find(|k| k.1 == kind)?.0,
                    fire_at: fire_at.parse().ok()?,
                    missed: missed.parse().ok()?,
                    earlier_missed: earlier.parse().ok()?,
                    snoozed_until: match snoozed {
                        "-" => None,
                        until => Some(until.parse().ok()?),
                    },
                });
            }
            ["catalog"] => {
                self.known.get_or_insert_default();
            }
            ["known", seen, before, schedule, id] => {
                self.known.get_or_insert_default().push(Known {
                    id: unescape(id),
                    minutes_before: before.parse().ok()?,
                    schedule: schedule.to_owned(),
                    seen: seen.parse().ok()?,
                });
            }
            ["handled", fire_at, occurrence, before, source] => self.handled.push(Handled {
                key: key(occurrence, before, source)?,
                fire_at: fire_at.parse().ok()?,
            }),
            _ => return None,
        }
        Some(())
    }
}

#[cfg(test)]
#[path = "alarms_tests.rs"]
mod tests;
