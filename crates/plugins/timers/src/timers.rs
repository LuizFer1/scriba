//! Pomodoro (D35), contagens regressivas e cronômetro avulso (D18). É estado do
//! aplicativo, fora do vault, e sobrevive a reinícios; só as sessões de foco
//! vão para o registro de tempo do vault.

use std::path::{Path, PathBuf};

use gpui_kit::{App, AppContext as _, Context, Entity, Global, SharedString, SystemNotification};
use jiff::civil::Date;
use jiff::{Timestamp, Zoned};
use scriba_features::time::pomodoro::{Outcome, Phase, Pomodoro, PomodoroConfig, Status};
use scriba_features::time::timelog::{Session, append_session};
use scriba_features::time::timers::{Countdown, CountdownStatus, Stopwatch};
use serde_json::{Value, json};

use crate::alarm_notice;
use scriba_plugin_tracking::tracking;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::{Registrar, is_on};
use scriba_shell::views::host;
use scriba_shell::views::runtime::{self, Service};

const STATE_FILE: &str = "timers.json";
const SETTING: &str = "pomodoro";

/// Algo a avisar ao usuário.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Alert {
    pub tag: String,
    pub title: String,
    pub body: String,
}

/// Os timers do aplicativo.
struct Shared(Entity<Timers>);

impl Global for Shared {}

pub fn shared(cx: &App) -> Entity<Timers> {
    cx.global::<Shared>().0.clone()
}

/// O serviço do pomodoro, das contagens e do cronômetro avulso.
pub(super) fn register(cx: &mut Registrar) {
    let timers = cx.new(|_| Timers::default());
    cx.observe(&timers, |_, cx| runtime::timing_changed(cx))
        .detach();
    cx.set_global(Shared(timers));
    runtime::register_service(
        cx,
        Service {
            start: |cx| shared(cx).update(cx, |timers, cx| timers.load(cx)),
            vault_changed: |root, cx| {
                let root = root.map(Path::to_path_buf);
                shared(cx).update(cx, |timers, cx| timers.set_root(root, cx));
            },
            tick: |now, heartbeat, cx| {
                let timers = shared(cx);
                let alerts = timers.update(cx, |timers, cx| timers.tick(now, cx));
                announce(alerts, cx);
                if heartbeat {
                    timers.read(cx).save(cx);
                }
            },
            running: |cx| shared(cx).read(cx).anything_running(),
            quit: |cx| shared(cx).read(cx).save(cx),
            off: |cx| {
                shared(cx).update(cx, |timers, cx| timers.unload(cx));
                alarm_notice::clear(cx);
            },
            ..Service::IDLE
        },
    );
}

/// Mostra os avisos do sistema e toca o som.
pub fn announce(alerts: Vec<Alert>, cx: &mut App) {
    if alerts.is_empty() {
        return;
    }
    for alert in alerts {
        // Dentro do app o aviso diz também os focos do dia, como no desenho.
        if alert.tag == "pomodoro" {
            let title = alert.title.clone();
            let today = host::today(cx);
            let body = shared(cx).read(cx).next_today(today);
            cx.defer(move |cx| alarm_notice::show_phase(title, body.to_string(), cx));
        }
        cx.show_system_notification(SystemNotification {
            tag: alert.tag.into(),
            title: alert.title.into(),
            body: alert.body.into(),
            actions: Vec::new(),
        });
    }
    if shared(cx).read(cx).sound() {
        host::effects(cx).play_sound();
    }
}

pub struct Timers {
    pomodoro: Pomodoro,
    countdowns: Vec<Countdown>,
    stopwatch: Stopwatch,
    sound: bool,
    root: Option<PathBuf>,
    /// Sessões de foco que ainda não puderam ir para o registro.
    unlogged: Vec<Session>,
    /// Focos completos no dia guardado; outro dia começa do zero.
    focus_day: Option<Date>,
    focus_count: u32,
    /// O estado salvo já foi lido: antes disso, gravar apagaria o do disco.
    loaded: bool,
}

impl Default for Timers {
    fn default() -> Self {
        Self {
            pomodoro: Pomodoro::new(PomodoroConfig::default()),
            countdowns: Vec::new(),
            stopwatch: Stopwatch::default(),
            sound: true,
            root: None,
            unlogged: Vec::new(),
            focus_day: None,
            focus_count: 0,
            loaded: false,
        }
    }
}

fn number(value: &Value, key: &str, default: u32) -> u32 {
    value[key]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(default)
}

pub fn phase_name(phase: Phase) -> gpui_kit::SharedString {
    t(match phase {
        Phase::Focus => "pomodoro.phase.focus",
        Phase::ShortBreak => "pomodoro.phase.short_break",
        Phase::LongBreak => "pomodoro.phase.long_break",
    })
}

impl Timers {
    /// Recupera a configuração e o que ficou salvo da última execução.
    pub fn load(&mut self, cx: &mut Context<Self>) {
        self.loaded = true;
        let saved = host::setting(cx, SETTING).unwrap_or(Value::Null);
        let default = PomodoroConfig::default();
        let config = PomodoroConfig {
            focus_minutes: number(&saved, "focus", default.focus_minutes),
            short_break_minutes: number(&saved, "short_break", default.short_break_minutes),
            long_break_minutes: number(&saved, "long_break", default.long_break_minutes),
            long_break_every: number(&saved, "long_every", default.long_break_every),
        };
        self.sound = saved["sound"].as_bool().unwrap_or(true);
        self.pomodoro = Pomodoro::new(config);
        let Some(state) = host::read_state(cx, STATE_FILE)
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        else {
            return;
        };
        if let Some(Ok(pomodoro)) = state["pomodoro"].as_str().map(Pomodoro::from_text) {
            self.pomodoro = pomodoro;
            self.pomodoro.set_config(config);
        }
        self.countdowns = state["countdowns"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|text| Countdown::from_text(text.as_str()?).ok())
            .collect();
        if let Some(Ok(stopwatch)) = state["stopwatch"].as_str().map(Stopwatch::from_text) {
            self.stopwatch = stopwatch;
        }
        self.focus_day = state["focus_day"].as_str().and_then(|day| day.parse().ok());
        self.focus_count = number(&state, "focus_count", 0);
        // Com o app fechado o foco não correu: pausa no último sinal de vida.
        if self.pomodoro.status() == Status::Running {
            let alive = state["alive"]
                .as_str()
                .and_then(|text| text.parse::<Timestamp>().ok());
            if let Some(alive) = alive {
                let now = host::now(cx);
                let alive = alive.to_zoned(now.time_zone().clone());
                let outcome = self.pomodoro.pause(&alive);
                self.unlogged.extend(outcome.sessions);
            }
        }
        cx.notify();
    }

    /// O plugin saiu: como ao fechar o app, o foco pausa e o estado é gravado;
    /// depois nada fica na memória.
    fn unload(&mut self, cx: &mut Context<Self>) {
        // A pausa registra a sessão e grava, esteja o foco correndo ou não.
        self.pause(cx);
        // O que ainda não foi para o registro espera por ele.
        let unlogged = std::mem::take(&mut self.unlogged);
        *self = Self {
            unlogged,
            ..Self::default()
        };
        cx.notify();
    }

    pub fn save(&self, cx: &App) {
        if !self.loaded {
            return;
        }
        let state = json!({
            "alive": host::now(cx).timestamp().to_string(),
            "pomodoro": self.pomodoro.to_text(),
            "countdowns": self.countdowns.iter().map(Countdown::to_text).collect::<Vec<_>>(),
            "stopwatch": self.stopwatch.to_text(),
            "focus_day": self.focus_day.map(|day| day.to_string()),
            "focus_count": self.focus_count,
        });
        host::write_state(cx, STATE_FILE, &state.to_string());
    }

    /// As sessões de foco passam a ir para este vault. Um foco em andamento é
    /// pausado antes, para o trecho ficar no vault em que foi feito.
    pub fn set_root(&mut self, root: Option<PathBuf>, cx: &mut Context<Self>) {
        if self.root.is_some() && self.root != root && self.pomodoro.status() == Status::Running {
            let outcome = self.pomodoro.pause(&host::now(cx));
            self.apply(outcome, cx);
        }
        self.root = root;
        self.flush(cx);
        cx.notify();
    }

    fn flush(&mut self, cx: &mut Context<Self>) {
        let Some(root) = &self.root else {
            return;
        };
        let before = self.unlogged.len();
        self.unlogged
            .retain(|session| match append_session(root, session) {
                Ok(_) => false,
                Err(error) => {
                    eprintln!("scriba: sessão de foco não registrada: {error}");
                    true
                }
            });
        if self.unlogged.len() < before {
            // O que foi registrado entra nos totais e nos relatórios.
            cx.defer(|cx| {
                let tracker = tracking::shared(cx);
                let today = host::today(cx);
                tracker.update(cx, |tracker, cx| tracker.reload(today, cx));
            });
        }
    }

    /// Registra o que a operação produziu e devolve o aviso de fim de fase.
    fn apply(&mut self, mut outcome: Outcome, cx: &mut Context<Self>) -> Option<Alert> {
        // Sem Tarefas, a ligação fica guardada mas não se vê: o foco vai sem ela.
        if !is_on(cx, "tasks") {
            for session in &mut outcome.sessions {
                (session.task, session.note) = (None, None);
            }
        }
        if outcome.finished == Some(Phase::Focus) {
            let today = host::today(cx);
            self.focus_count = self.focuses_on(today) + 1;
            self.focus_day = Some(today);
        }
        let alert = outcome.finished.map(|phase| Alert {
            tag: "pomodoro".into(),
            title: tf("pomodoro.finished", &[("phase", &phase_name(phase))]).into(),
            body: tf(
                "pomodoro.next",
                &[("phase", &phase_name(self.pomodoro.phase()))],
            )
            .into(),
        });
        self.unlogged.extend(outcome.sessions);
        self.flush(cx);
        self.save(cx);
        cx.notify();
        alert
    }

    fn focuses_on(&self, day: Date) -> u32 {
        if self.focus_day == Some(day) {
            self.focus_count
        } else {
            0
        }
    }

    /// O corpo do aviso de fase dentro do app: a próxima fase e os focos do dia.
    pub fn next_today(&self, today: Date) -> SharedString {
        let count = self.focuses_on(today);
        let form = if count == 1 { "one" } else { "other" };
        tf(
            &format!("pomodoro.next_today.{form}"),
            &[
                ("phase", &phase_name(self.pomodoro.phase())),
                ("count", &count.to_string()),
            ],
        )
    }

    pub fn pomodoro(&self) -> &Pomodoro {
        &self.pomodoro
    }

    pub fn countdowns(&self) -> &[Countdown] {
        &self.countdowns
    }

    pub fn stopwatch(&self) -> &Stopwatch {
        &self.stopwatch
    }

    pub fn sound(&self) -> bool {
        self.sound
    }

    pub fn can_log(&self) -> bool {
        self.root.is_some()
    }

    /// Começa ou retoma.
    pub fn start(&mut self, cx: &mut Context<Self>) -> Option<Alert> {
        let now = host::now(cx);
        let outcome = if self.pomodoro.status() == Status::Paused {
            self.pomodoro.resume(&now)
        } else {
            self.pomodoro.start(&now)
        };
        self.apply(outcome, cx)
    }

    pub fn pause(&mut self, cx: &mut Context<Self>) -> Option<Alert> {
        let outcome = self.pomodoro.pause(&host::now(cx));
        self.apply(outcome, cx)
    }

    pub fn skip(&mut self, cx: &mut Context<Self>) -> Option<Alert> {
        let outcome = self.pomodoro.skip(&host::now(cx));
        self.apply(outcome, cx)
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) -> Option<Alert> {
        let outcome = self.pomodoro.stop(&host::now(cx));
        self.apply(outcome, cx)
    }

    /// Liga o pomodoro a uma tarefa (ou a nenhuma).
    pub fn set_task(
        &mut self,
        task: Option<String>,
        note: Option<String>,
        cx: &mut Context<Self>,
    ) -> Option<Alert> {
        let outcome = self.pomodoro.set_task(task, note, &host::now(cx));
        self.apply(outcome, cx)
    }

    /// Muda durações e som, gravando nas configurações.
    pub fn configure(&mut self, config: PomodoroConfig, sound: bool, cx: &mut Context<Self>) {
        let config = PomodoroConfig {
            focus_minutes: config.focus_minutes.clamp(1, 600),
            short_break_minutes: config.short_break_minutes.clamp(1, 600),
            long_break_minutes: config.long_break_minutes.clamp(1, 600),
            long_break_every: config.long_break_every.min(24),
        };
        self.pomodoro.set_config(config);
        self.sound = sound;
        host::set_setting(
            cx,
            SETTING,
            json!({
                "focus": config.focus_minutes,
                "short_break": config.short_break_minutes,
                "long_break": config.long_break_minutes,
                "long_every": config.long_break_every,
                "sound": sound,
            }),
        );
        self.save(cx);
        cx.notify();
    }

    pub fn add_countdown(&mut self, seconds: u32, label: Option<String>, cx: &mut Context<Self>) {
        let mut countdown = Countdown::new(seconds, label);
        countdown.start(host::now(cx).timestamp());
        self.countdowns.push(countdown);
        self.save(cx);
        cx.notify();
    }

    /// Alterna entre correr e pausar; uma terminada recomeça.
    pub fn toggle_countdown(&mut self, index: usize, cx: &mut Context<Self>) {
        let now = host::now(cx).timestamp();
        let Some(countdown) = self.countdowns.get_mut(index) else {
            return;
        };
        match countdown.status() {
            CountdownStatus::Running => countdown.pause(now),
            CountdownStatus::Finished => {
                countdown.reset();
                countdown.start(now);
            }
            CountdownStatus::Idle | CountdownStatus::Paused => countdown.start(now),
        }
        self.save(cx);
        cx.notify();
    }

    pub fn remove_countdown(&mut self, index: usize, cx: &mut Context<Self>) {
        if index < self.countdowns.len() {
            self.countdowns.remove(index);
            self.save(cx);
            cx.notify();
        }
    }

    pub fn toggle_stopwatch(&mut self, cx: &mut Context<Self>) {
        let now = host::now(cx).timestamp();
        if self.stopwatch.is_running() {
            self.stopwatch.pause(now);
        } else {
            self.stopwatch.start(now);
        }
        self.save(cx);
        cx.notify();
    }

    pub fn reset_stopwatch(&mut self, cx: &mut Context<Self>) {
        self.stopwatch.reset();
        self.save(cx);
        cx.notify();
    }

    pub fn anything_running(&self) -> bool {
        self.pomodoro.status() == Status::Running
            || self.stopwatch.is_running()
            || self
                .countdowns
                .iter()
                .any(|countdown| countdown.status() == CountdownStatus::Running)
    }

    /// Chamado a cada segundo enquanto algo corre, e ao acordar.
    pub fn tick(&mut self, now: &Zoned, cx: &mut Context<Self>) -> Vec<Alert> {
        let mut alerts = Vec::new();
        let outcome = self.pomodoro.tick(now);
        if outcome.finished.is_some() || !outcome.sessions.is_empty() {
            alerts.extend(self.apply(outcome, cx));
        }
        let mut finished = false;
        for (index, countdown) in self.countdowns.iter_mut().enumerate() {
            if countdown.tick(now.timestamp()) {
                finished = true;
                alerts.push(Alert {
                    tag: format!("countdown:{index}"),
                    title: t("pomodoro.countdown.finished").into(),
                    body: countdown.label.clone().unwrap_or_default(),
                });
            }
        }
        if finished {
            self.save(cx);
        }
        cx.notify();
        alerts
    }
}
