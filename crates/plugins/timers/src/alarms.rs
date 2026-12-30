//! Alarmes e lembretes (D18, D46): confere o que venceu, avisa pelo sistema e
//! dorme até o próximo. O estado (pendentes, soneca, dispensados) fica fora do
//! vault; os alarmes em si são notas.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::time::Duration;

use gpui_kit::{
    App, AppContext as _, Context, Entity, Global, SharedString, SystemNotification,
    SystemNotificationAction, Task as Job, Window,
};
use jiff::civil::DateTime;
use jiff::{Timestamp, Zoned};
use scriba_core::dates::When;
use scriba_core::vault::VaultPath;
use scriba_features::time::alarms::{AlarmState, Firing, Key, Snooze, Source};
use scriba_features::time::events::{Event, EventKind};
use scriba_plugin_calendar::event_dialog::{create_event_note, file_name};
use scriba_plugin_calendar::event_facts;

use crate::{alarm_notice, timers};
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::ui::time::when_label;
use scriba_shell::views::runtime::{self, Service};
use scriba_shell::views::{host, vault_scan};
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::fs::FsError;

/// Chave da pasta de eventos na configuração do vault.
/// Teto do sono: o relógio pode mudar enquanto se espera.
const MAX_SLEEP: i64 = 60;
/// Avisos perdidos mostrados um a um; o resto vira um só.
const MAX_NOTICES: usize = 3;

#[derive(Default)]
pub struct Alarms {
    state: AlarmState,
    file: Option<String>,
    /// O vault já foi conferido uma vez desde que abriu.
    checked: bool,
    sources: Vec<Source>,
    /// `sources` já saiu de uma leitura do vault. Conferir antes disso daria a
    /// agenda inteira por nova na conferência seguinte.
    loaded: bool,
    /// Chaves dos avisos enviados; a posição é o número da etiqueta.
    keys: Vec<Key>,
    wake: Option<Job<()>>,
}

/// Os alarmes do aplicativo.
struct Shared(Entity<Alarms>);

impl Global for Shared {}

pub fn shared(cx: &App) -> Entity<Alarms> {
    cx.global::<Shared>().0.clone()
}

/// O serviço dos alarmes, relidos a cada mudança das notas.
pub(super) fn register(cx: &mut Registrar) {
    // O mesmo leitor do calendário: roda uma vez por nota.
    vault_scan::register_reader(cx, event_facts::reader());
    let alarms = cx.new(|_| Alarms::default());
    cx.set_global(Shared(alarms));
    host::register_notice_click(cx, alarm_notice::TAGS, alarm_notice::clicked);
    let scan = vault_scan::shared(cx);
    cx.observe(&scan, |_, cx| {
        shared(cx).update(cx, |alarms, cx| alarms.refresh(cx));
    })
    .detach();
    runtime::register_service(
        cx,
        Service {
            vault_changed: |root, cx| {
                let alarms = shared(cx);
                alarms.update(cx, |alarms, cx| alarms.set_root(root, cx));
                // Religado, a leitura pode não mudar e não avisar. Adiado, para
                // os timers já terem lido se há som.
                cx.defer(move |cx| alarms.update(cx, |alarms, cx| alarms.refresh(cx)));
            },
            woke: |cx| shared(cx).update(cx, |alarms, cx| alarms.check(cx)),
            ..Service::IDLE
        },
    );
}

/// Nome de um alarme: o da nota, sem a extensão.
pub fn name_of(key: &Key) -> String {
    Path::new(&key.source)
        .file_stem()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| key.source.clone())
}

fn notification(tag: String, title: String, body: SharedString) -> SystemNotification {
    let action = |id: &str, label: SharedString| SystemNotificationAction {
        id: id.to_owned().into(),
        label,
    };
    SystemNotification {
        tag: tag.into(),
        title: title.into(),
        body,
        actions: vec![
            action("snooze5", t("alarm.toast.snooze5")),
            action("snooze10", t("alarm.toast.snooze10")),
            action("snooze15", t("alarm.toast.snooze15")),
            action("dismiss", t("alarm.dismiss")),
        ],
    }
}

/// Texto de um aviso: quando era, por que apareceu e quantos se perderam antes.
pub fn describe(firing: &Firing, now: &Zoned) -> SharedString {
    let when = when_label(firing.key.occurrence, now);
    let key = if firing.missed {
        "alarm.body.missed"
    } else if firing.key.minutes_before > 0 {
        "alarm.body.before"
    } else {
        "alarm.body.now"
    };
    let body = tf(
        key,
        &[
            ("when", &when),
            ("minutes", &firing.key.minutes_before.to_string()),
        ],
    );
    if firing.earlier_missed == 0 {
        return body;
    }
    let count = firing.earlier_missed.to_string();
    format!("{body} {}", tf("alarm.earlier", &[("count", &count)])).into()
}

impl Alarms {
    /// Troca de vault.
    pub fn set_root(&mut self, root: Option<&Path>, cx: &mut Context<Self>) {
        *self = Self::default();
        if let Some(root) = root {
            let mut hasher = DefaultHasher::new();
            root.hash(&mut hasher);
            let file = format!("alarms-{:016x}.txt", hasher.finish());
            if let Some(text) = host::read_state(cx, &file) {
                match AlarmState::from_text(&text) {
                    Ok(state) => self.state = state,
                    Err(error) => eprintln!("scriba: estado dos alarmes ilegível: {error}"),
                }
            }
            self.file = Some(file);
        }
        cx.notify();
    }

    fn save(&self, cx: &App) {
        if let Some(file) = &self.file {
            host::write_state(cx, file, &self.state.to_text());
        }
    }

    /// Avisos que pedem atenção agora (sem os em soneca).
    pub fn pending(&self, now: &Zoned) -> Vec<Firing> {
        let now = now.timestamp();
        self.state
            .pending()
            .iter()
            .filter(|firing| firing.snoozed_until.is_none_or(|until| until <= now))
            .cloned()
            .collect()
    }

    /// Relê os alarmes das notas e confere.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let scan = vault_scan::shared(cx);
        let scan = scan.read(cx);
        // Conferir sem ter lido o vault perderia o que venceu com o app fechado.
        if !scan.is_ready() {
            return;
        }
        self.sources = event_facts::events(scan)
            .map(|(path, event)| Source::Event {
                id: path.as_str().to_owned(),
                event: event.clone(),
            })
            .collect();
        self.loaded = true;
        self.check(cx);
    }

    /// Confere o que venceu, avisa e marca a próxima hora de acordar.
    pub fn check(&mut self, cx: &mut Context<Self>) {
        let scan = vault_scan::shared(cx);
        if self.file.is_none() || !self.loaded || !scan.read(cx).is_ready() {
            return;
        }
        let now = host::now(cx);
        let check = self.state.check(&self.sources, &now);
        let first = !std::mem::replace(&mut self.checked, true);
        let mut notices = 0;
        for firing in check.due.iter().chain(&check.missed) {
            if notices == MAX_NOTICES && firing.missed {
                continue;
            }
            notices += 1;
            self.notify_os(firing, cx);
        }
        // Grava sempre: sem o instante da última conferência, o que vencer com o
        // app fechado não seria reconhecido como perdido.
        self.save(cx);
        if (!check.due.is_empty() || !check.missed.is_empty())
            && timers::shared(cx).read(cx).sound()
        {
            host::effects(cx).play_sound();
        }
        // O que ficou pendente aparece ao abrir (D46).
        if first && !self.pending(&now).is_empty() {
            cx.defer(alarm_notice::show_alarms);
        }
        self.sleep(&now, cx);
        cx.notify();
    }

    fn sleep(&mut self, now: &Zoned, cx: &mut Context<Self>) {
        let Some(next) = self.state.next_wake(&self.sources, now) else {
            self.wake = None;
            return;
        };
        let seconds = (next.as_second() - now.timestamp().as_second()).clamp(1, MAX_SLEEP);
        let wait = Duration::from_secs(seconds.unsigned_abs());
        self.wake = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| this.check(cx)).ok();
        }));
    }

    fn notify_os(&mut self, firing: &Firing, cx: &mut Context<Self>) {
        let index = self
            .keys
            .iter()
            .position(|key| *key == firing.key)
            .unwrap_or_else(|| {
                self.keys.push(firing.key.clone());
                self.keys.len() - 1
            });
        let (title, body) = (name_of(&firing.key), describe(firing, &host::now(cx)));
        cx.show_system_notification(notification(
            format!("alarm:{index}"),
            title.clone(),
            body.clone(),
        ));
        // Adiado: o aviso mexe na janela, que pode estar em atualização.
        let (tag, key) = (format!("alarm:{index}"), firing.key.clone());
        cx.defer(move |cx| alarm_notice::show_alarm(tag, key, title, body.into(), cx));
    }

    /// A chave de uma etiqueta `alarm:N`.
    pub fn key_of(&self, tag: &str) -> Option<Key> {
        let index: usize = tag.strip_prefix("alarm:")?.parse().ok()?;
        self.keys.get(index).cloned()
    }

    /// A etiqueta do aviso de um alarme.
    pub fn tag_of(&self, key: &Key) -> Option<String> {
        let index = self.keys.iter().position(|known| known == key)?;
        Some(format!("alarm:{index}"))
    }

    fn close_notice(&self, key: &Key, cx: &mut Context<Self>) {
        if let Some(tag) = self.tag_of(key) {
            cx.dismiss_system_notification(&tag).detach();
            cx.defer(move |cx| alarm_notice::close(tag, cx));
        }
    }

    pub fn snooze(&mut self, key: &Key, snooze: Snooze, cx: &mut Context<Self>) {
        let now = host::now(cx);
        if self.state.snooze(key, snooze, &now) {
            self.close_notice(key, cx);
            self.save(cx);
            self.sleep(&now, cx);
            cx.notify();
        }
    }

    pub fn dismiss(&mut self, key: &Key, cx: &mut Context<Self>) {
        if self.state.dismiss(key) {
            self.close_notice(key, cx);
            self.save(cx);
            cx.notify();
        }
    }

    /// Próximo disparo conhecido.
    pub fn next(&self, now: &Zoned) -> Option<Timestamp> {
        self.state.next_wake(&self.sources, now)
    }
}

/// Cria a nota de um alarme avulso na pasta de eventos, sem sobrescrever nada.
pub fn create_alarm(
    workspace: &mut Workspace,
    title: &str,
    at: DateTime,
    _window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<VaultPath, FsError> {
    let when = When::parse(&at.strftime("%Y-%m-%d %H:%M").to_string()).ok_or(FsError::Io)?;
    let mut event = Event::new(when);
    event.kind = EventKind::Alarm;
    let mut name = file_name(title);
    if name.is_empty() {
        name = t("alarm.default_name").into();
    }
    create_event_note(workspace, &name, &event, cx)
}
