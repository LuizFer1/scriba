//! Cronômetro e contagem regressiva avulsos (D18): efêmeros, sobrevivem a
//! reinício pelo blob de [`Stopwatch::to_text`] / [`Countdown::to_text`], que a
//! interface guarda fora do vault.
//!
//! A cronometragem de uma tarefa é outra coisa: gera sessão e usa
//! [`RunningSession`](super::timelog::RunningSession).

use jiff::Timestamp;

use super::TimeError;
use super::state::{Reader, Writer};

const STOPWATCH: &str = "scriba-stopwatch 1";
const COUNTDOWN: &str = "scriba-countdown 1";

fn since_now(since: Option<Timestamp>, now: Timestamp) -> i64 {
    since.map_or(0, |since| (now.as_second() - since.as_second()).max(0))
}

fn whole(now: Timestamp) -> Timestamp {
    Timestamp::from_second(now.as_second()).unwrap_or(now)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Stopwatch {
    elapsed: i64,
    since: Option<Timestamp>,
}

impl Stopwatch {
    pub fn is_running(&self) -> bool {
        self.since.is_some()
    }

    /// Começa ou retoma.
    pub fn start(&mut self, now: Timestamp) {
        self.since.get_or_insert(whole(now));
    }

    pub fn pause(&mut self, now: Timestamp) {
        self.elapsed = self.elapsed_seconds(now);
        self.since = None;
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn elapsed_seconds(&self, now: Timestamp) -> i64 {
        self.elapsed + since_now(self.since, now)
    }

    pub fn to_text(&self) -> String {
        let mut state = Writer::new(STOPWATCH);
        state.put("elapsed", self.elapsed);
        state.put_some("since", self.since);
        state.finish()
    }

    pub fn from_text(text: &str) -> Result<Self, TimeError> {
        let state = Reader::new(STOPWATCH, text)?;
        Ok(Self {
            elapsed: state.required("elapsed")?,
            since: state.optional("since")?,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountdownStatus {
    Idle,
    Running,
    Paused,
    Finished,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Countdown {
    pub label: Option<String>,
    duration: i64,
    elapsed: i64,
    since: Option<Timestamp>,
    finished: bool,
}

impl Countdown {
    pub fn new(duration_seconds: u32, label: Option<String>) -> Self {
        Self {
            label,
            duration: i64::from(duration_seconds),
            elapsed: 0,
            since: None,
            finished: false,
        }
    }

    pub fn duration_seconds(&self) -> i64 {
        self.duration
    }

    pub fn status(&self) -> CountdownStatus {
        match (self.finished, self.since, self.elapsed) {
            (true, _, _) => CountdownStatus::Finished,
            (false, Some(_), _) => CountdownStatus::Running,
            (false, None, 0) => CountdownStatus::Idle,
            (false, None, _) => CountdownStatus::Paused,
        }
    }

    /// Começa ou retoma; não faz nada depois de terminada.
    pub fn start(&mut self, now: Timestamp) {
        if !self.finished {
            self.since.get_or_insert(whole(now));
        }
    }

    pub fn pause(&mut self, now: Timestamp) {
        self.elapsed = (self.elapsed + since_now(self.since, now)).min(self.duration);
        self.since = None;
    }

    pub fn reset(&mut self) {
        self.elapsed = 0;
        self.since = None;
        self.finished = false;
    }

    pub fn remaining_seconds(&self, now: Timestamp) -> i64 {
        if self.finished {
            return 0;
        }
        (self.duration - self.elapsed - since_now(self.since, now)).max(0)
    }

    /// Quando termina, se estiver correndo.
    pub fn deadline(&self) -> Option<Timestamp> {
        let since = self.since?.as_second();
        Timestamp::from_second(since.saturating_add((self.duration - self.elapsed).max(0))).ok()
    }

    /// `true` uma única vez, quando chega ao fim.
    pub fn tick(&mut self, now: Timestamp) -> bool {
        let done = self.since.is_some() && self.remaining_seconds(now) == 0;
        if done {
            self.elapsed = self.duration;
            self.since = None;
            self.finished = true;
        }
        done
    }

    pub fn to_text(&self) -> String {
        let mut state = Writer::new(COUNTDOWN);
        state.put("duration", self.duration);
        state.put("elapsed", self.elapsed);
        state.put_some("since", self.since);
        state.put("finished", self.finished);
        state.put_some("label", self.label.as_ref());
        state.finish()
    }

    pub fn from_text(text: &str) -> Result<Self, TimeError> {
        let state = Reader::new(COUNTDOWN, text)?;
        Ok(Self {
            label: state.text("label"),
            duration: state.required("duration")?,
            elapsed: state.required("elapsed")?,
            since: state.optional("since")?,
            finished: state.required("finished")?,
        })
    }
}

#[cfg(test)]
#[path = "timers_tests.rs"]
mod tests;
