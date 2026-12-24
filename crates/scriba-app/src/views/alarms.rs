//! Alarmes e lembretes (D18, D46): confere o que venceu, avisa pelo sistema e
//! dorme até o próximo. O estado (pendentes, soneca, dispensados) fica fora do
//! vault; os alarmes em si são notas.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::time::Duration;

use gpui_kit::{
    Context, SharedString, SystemNotification, SystemNotificationAction, Task as Job, Window,
};
use jiff::civil::DateTime;
use jiff::{Timestamp, Zoned};
use scriba_core::dates::When;
use scriba_core::vault::VaultPath;
use scriba_features::time::alarms::{AlarmState, Firing, Key, Snooze, Source};
use scriba_features::time::events::{Event, EventKind};

use super::{Services, host};
use crate::i18n::{t, tf};
use crate::workspace::Workspace;
use crate::workspace::fs::FsError;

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

/// Data em linguagem natural: "hoje, 11:18", "amanhã, 09:00" ou o dia completo.
pub fn when_label(at: DateTime, now: &Zoned) -> String {
    natural("time.when", at, now)
}

/// A mesma data numa frase: "ontem às 17:40".
pub fn when_at_label(at: DateTime, now: &Zoned) -> String {
    natural("time.when_at", at, now)
}

fn natural(prefix: &str, at: DateTime, now: &Zoned) -> String {
    let day = match (at.date() - now.date()).get_days() {
        0 => "today",
        1 => "tomorrow",
        -1 => "yesterday",
        _ => "other",
    };
    tf(
        &format!("{prefix}.{day}"),
        &[
            ("day", &format!("{:02}", at.day())),
            ("month", &format!("{:02}", at.month())),
            ("year", &at.year().to_string()),
            ("time", &at.strftime("%H:%M").to_string()),
        ],
    )
    .to_string()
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

    fn save(&self, cx: &gpui_kit::App) {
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
        let scan = cx.global::<Services>().scan.clone();
        let scan = scan.read(cx);
        // Conferir sem ter lido o vault perderia o que venceu com o app fechado.
        if !scan.is_ready() {
            return;
        }
        self.sources = scan
            .events()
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
        let scan = cx.global::<Services>().scan.clone();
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
            && cx.global::<Services>().timers.read(cx).sound()
        {
            host::effects(cx).play_sound();
        }
        // O que ficou pendente aparece ao abrir (D46).
        if first && !self.pending(&now).is_empty() {
            cx.defer(super::tray::show_alarms);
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
        cx.defer(move |cx| super::alarm_notice::show_alarm(tag, key, title, body.into(), cx));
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
            cx.defer(move |cx| super::alarm_notice::close(tag, cx));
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

/// Um nome de arquivo válido nos dois sistemas.
pub fn file_name(title: &str) -> String {
    let name: String = title
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '#' | '^' | '[' | ']' => '-',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    name.trim().trim_matches('.').trim().to_owned()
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

/// Cria a nota de um evento na pasta de eventos do vault, sem sobrescrever
/// nada: um nome já usado ganha um número.
pub fn create_event_note(
    workspace: &mut Workspace,
    name: &str,
    event: &Event,
    cx: &mut Context<Workspace>,
) -> Result<VaultPath, FsError> {
    let folder = workspace
        .store()
        .read(cx)
        .config()
        .events_folder()
        .trim_matches('/')
        .to_owned();
    let folder = if folder.is_empty() {
        None
    } else {
        Some(VaultPath::new(&folder).map_err(|_| FsError::NameInvalid)?)
    };
    let fs = workspace
        .vault()
        .read(cx)
        .fs
        .clone()
        .ok_or(FsError::NotFound)?;
    let name = fs.free_name(folder.as_ref(), name, ".md");
    let path = match &folder {
        Some(folder) => format!("{folder}/{name}"),
        None => name,
    };
    let path = if path.ends_with(".md") {
        path
    } else {
        format!("{path}.md")
    };
    let path = VaultPath::new(&path).map_err(|_| FsError::NameInvalid)?;
    let content = event.apply_to("");
    fs.create_note_at(&path, &content)?;
    workspace
        .index()
        .update(cx, |index, cx| index.note_saved(&path, &content, cx));
    let scan = cx.global::<Services>().scan.clone();
    scan.update(cx, |scan, cx| scan.put(&path, &content, cx));
    Ok(path)
}
