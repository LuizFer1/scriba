//! Pomodoro (D35) como máquina de estados pura.
//!
//! Só o foco gera sessões. Cada trecho de foco encerrado (por pausa,
//! interrupção ou fim) vira uma sessão própria, e apenas o trecho que completa
//! o foco tem `completed:: true`; contar esses é contar pomodoros.
//!
//! Ao fim de uma fase, a próxima fica parada à espera de [`Pomodoro::start`].
//! Um `tick` atrasado encerra a fase no prazo, não no instante do `tick`. Se o
//! relógio voltar, o trecho conta como zero.
//!
//! Depois de reabrir o app, restaure com [`Pomodoro::from_text`] e chame
//! [`Pomodoro::pause`] com o último instante em que o app estava aberto, para
//! não contar o tempo fechado.

use jiff::{Timestamp, Zoned};

use super::state::{Reader, Writer};
use super::timelog::{Kind, Session};
use super::{Stamp, TimeError};

const HEADER: &str = "scriba-pomodoro 1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PomodoroConfig {
    pub focus_minutes: u32,
    pub short_break_minutes: u32,
    pub long_break_minutes: u32,
    /// Pausa longa a cada N focos completos; 0 desliga.
    pub long_break_every: u32,
}

impl Default for PomodoroConfig {
    fn default() -> Self {
        Self {
            focus_minutes: 25,
            short_break_minutes: 5,
            long_break_minutes: 15,
            long_break_every: 4,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Focus,
    ShortBreak,
    LongBreak,
}

impl Phase {
    fn name(self) -> &'static str {
        match self {
            Self::Focus => "focus",
            Self::ShortBreak => "short-break",
            Self::LongBreak => "long-break",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Idle,
    Running,
    Paused,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Running => "running",
            Self::Paused => "paused",
        }
    }
}

/// O que um evento produziu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Sessões a gravar no registro de tempo.
    pub sessions: Vec<Session>,
    /// Fase que chegou ao fim, para a interface avisar.
    pub finished: Option<Phase>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pomodoro {
    config: PomodoroConfig,
    task: Option<String>,
    note: Option<String>,
    phase: Phase,
    status: Status,
    completed: u32,
    /// Segundos já contados na fase, fora o trecho aberto.
    elapsed: i64,
    /// Início do trecho aberto.
    since: Option<Stamp>,
}

impl Pomodoro {
    pub fn new(config: PomodoroConfig) -> Self {
        Self {
            config,
            task: None,
            note: None,
            phase: Phase::Focus,
            status: Status::Idle,
            completed: 0,
            elapsed: 0,
            since: None,
        }
    }

    pub fn config(&self) -> PomodoroConfig {
        self.config
    }

    /// Vale também para a fase em andamento.
    pub fn set_config(&mut self, config: PomodoroConfig) {
        self.config = config;
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    pub fn status(&self) -> Status {
        self.status
    }

    /// Focos completos desde o último `stop`.
    pub fn completed_cycles(&self) -> u32 {
        self.completed
    }

    pub fn task(&self) -> Option<&str> {
        self.task.as_deref()
    }

    /// Duração da fase atual, em segundos (mínimo de um minuto).
    pub fn duration_seconds(&self) -> i64 {
        let minutes = match self.phase {
            Phase::Focus => self.config.focus_minutes,
            Phase::ShortBreak => self.config.short_break_minutes,
            Phase::LongBreak => self.config.long_break_minutes,
        };
        i64::from(minutes.max(1)) * 60
    }

    pub fn remaining_seconds(&self, now: &Zoned) -> i64 {
        let open = self.since.map_or(0, |since| {
            Stamp::from_zoned(now).seconds_since(since).max(0)
        });
        (self.duration_seconds() - self.elapsed - open).max(0)
    }

    /// Quando a fase termina, se estiver correndo.
    pub fn deadline(&self) -> Option<Timestamp> {
        let since = self.since?.timestamp().as_second();
        let left = (self.duration_seconds() - self.elapsed).max(0);
        Timestamp::from_second(since.saturating_add(left)).ok()
    }

    /// Troca a tarefa vinculada; o tempo já corrido fica na anterior.
    pub fn set_task(&mut self, task: Option<String>, note: Option<String>, now: &Zoned) -> Outcome {
        let mut outcome = self.tick(now);
        if self.status == Status::Running {
            self.close_stretch(Stamp::from_zoned(now), false, &mut outcome);
            self.since = Some(Stamp::from_zoned(now));
        }
        self.task = task;
        self.note = note;
        outcome
    }

    /// Começa a fase atual; se estiver pausada, retoma. Se o prazo da fase em
    /// andamento já passou, encerra-a e não começa a próxima.
    pub fn start(&mut self, now: &Zoned) -> Outcome {
        let outcome = self.tick(now);
        if outcome.finished.is_none() && self.status != Status::Running {
            self.status = Status::Running;
            self.since = Some(Stamp::from_zoned(now));
        }
        outcome
    }

    pub fn resume(&mut self, now: &Zoned) -> Outcome {
        if self.status == Status::Paused {
            self.start(now)
        } else {
            self.tick(now)
        }
    }

    pub fn pause(&mut self, now: &Zoned) -> Outcome {
        let mut outcome = self.tick(now);
        if self.status == Status::Running {
            self.close_stretch(Stamp::from_zoned(now), false, &mut outcome);
            self.status = Status::Paused;
        }
        outcome
    }

    /// Passa para a próxima fase sem esperar. Foco pulado não conta no ciclo.
    pub fn skip(&mut self, now: &Zoned) -> Outcome {
        let mut outcome = self.tick(now);
        // se o tick acabou de encerrar a fase, ela já foi passada
        if outcome.finished.is_none() {
            self.close_stretch(Stamp::from_zoned(now), false, &mut outcome);
            self.enter(match self.phase {
                Phase::Focus => Phase::ShortBreak,
                Phase::ShortBreak | Phase::LongBreak => Phase::Focus,
            });
        }
        outcome
    }

    /// Encerra o ciclo e zera a contagem.
    pub fn stop(&mut self, now: &Zoned) -> Outcome {
        let mut outcome = self.tick(now);
        self.close_stretch(Stamp::from_zoned(now), false, &mut outcome);
        self.enter(Phase::Focus);
        self.completed = 0;
        outcome
    }

    /// A fase que vem depois da atual: pausa longa a cada N focos, contando o que está acabando.
    pub fn next_phase(&self) -> Phase {
        let every = self.config.long_break_every;
        match self.phase {
            Phase::Focus if every > 0 && self.completed.saturating_add(1).is_multiple_of(every) => {
                Phase::LongBreak
            }
            Phase::Focus => Phase::ShortBreak,
            Phase::ShortBreak | Phase::LongBreak => Phase::Focus,
        }
    }

    pub fn tick(&mut self, now: &Zoned) -> Outcome {
        let mut outcome = Outcome::default();
        let Some(deadline) = self.deadline() else {
            return outcome;
        };
        if Stamp::from_zoned(now).timestamp() < deadline {
            return outcome;
        }
        let finished = self.phase;
        let end = Stamp::at(deadline, now.time_zone());
        self.close_stretch(end, true, &mut outcome);
        let next = self.next_phase();
        if finished == Phase::Focus {
            self.completed = self.completed.saturating_add(1);
        }
        self.enter(next);
        outcome.finished = Some(finished);
        outcome
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.status = Status::Idle;
        self.elapsed = 0;
        self.since = None;
    }

    /// Fecha o trecho aberto, gerando a sessão se for de foco.
    fn close_stretch(&mut self, end: Stamp, completed: bool, outcome: &mut Outcome) {
        let Some(since) = self.since.take() else {
            return;
        };
        let seconds = end.seconds_since(since).max(0);
        self.elapsed += seconds;
        if self.phase == Phase::Focus && (seconds > 0 || completed) {
            let end = if seconds > 0 { end } else { since };
            let mut session = Session::new(since, end);
            session.task = self.task.clone();
            session.note = self.note.clone();
            session.kind = Kind::Pomodoro;
            session.completed = Some(completed);
            outcome.sessions.push(session);
        }
    }

    pub fn to_text(&self) -> String {
        let mut state = Writer::new(HEADER);
        state.put("focus", self.config.focus_minutes);
        state.put("short-break", self.config.short_break_minutes);
        state.put("long-break", self.config.long_break_minutes);
        state.put("long-break-every", self.config.long_break_every);
        state.put("phase", self.phase.name());
        state.put("status", self.status.name());
        state.put("completed", self.completed);
        state.put("elapsed", self.elapsed);
        state.put_some("since", self.since);
        state.put_some("task", self.task.as_ref());
        state.put_some("note", self.note.as_ref());
        state.finish()
    }

    pub fn from_text(text: &str) -> Result<Self, TimeError> {
        let state = Reader::new(HEADER, text)?;
        let phase = state.text("phase").ok_or(TimeError::InvalidState)?;
        let status = state.text("status").ok_or(TimeError::InvalidState)?;
        let pomodoro = Self {
            config: PomodoroConfig {
                focus_minutes: state.required("focus")?,
                short_break_minutes: state.required("short-break")?,
                long_break_minutes: state.required("long-break")?,
                long_break_every: state.required("long-break-every")?,
            },
            task: state.text("task"),
            note: state.text("note"),
            phase: [Phase::Focus, Phase::ShortBreak, Phase::LongBreak]
                .into_iter()
                .find(|p| p.name() == phase)
                .ok_or(TimeError::InvalidState)?,
            status: [Status::Idle, Status::Running, Status::Paused]
                .into_iter()
                .find(|s| s.name() == status)
                .ok_or(TimeError::InvalidState)?,
            completed: state.required("completed")?,
            elapsed: state.required("elapsed")?,
            since: state
                .text("since")
                .map(|since| Stamp::parse(&since).ok_or(TimeError::InvalidState))
                .transpose()?,
        };
        if (pomodoro.status == Status::Running) != pomodoro.since.is_some() || pomodoro.elapsed < 0
        {
            return Err(TimeError::InvalidState);
        }
        Ok(pomodoro)
    }
}

#[cfg(test)]
#[path = "pomodoro_tests.rs"]
mod tests;
