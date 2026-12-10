//! As vistas de funcionalidades na janela de verdade, sobre um vault
//! temporário, com relógio manual e efeitos de sistema falsos.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::WindowExt as _;
use gpui_kit::{
    AppContext as _, Entity, Modifiers, SystemNotificationResponse, TestAppContext,
    VisualTestContext,
};
use jiff::Zoned;
use jiff::civil::date;
use jiff::tz::TimeZone;
use scriba_app::app;
use scriba_app::settings::Settings;
use scriba_app::views::host::{self, Effects, TrayCommand, TrayModel};
use scriba_app::views::task_panel::TaskPanel;
use scriba_app::views::timers_panel::TimersPanel;
use scriba_app::views::{self, Services, TASKS_VIEW, TIMERS_VIEW};
use scriba_app::workspace::Workspace;
use scriba_core::tasks::{Filter, GroupBy};
use scriba_core::time::Stamp;
use scriba_core::time::timelog::{RunningSession, load_running, read_range, save_running};
use tempfile::TempDir;

/// Quinta-feira.
const TODAY: &str = "2026-03-12";

#[derive(Default)]
struct Fake {
    sounds: Cell<usize>,
    hidden: Cell<usize>,
    autostart: Cell<Option<bool>>,
    tray: RefCell<TrayModel>,
    tray_available: Cell<bool>,
}

impl Effects for Fake {
    fn play_sound(&self) {
        self.sounds.set(self.sounds.get() + 1);
    }
    fn set_autostart(&self, enabled: bool) -> Result<(), String> {
        self.autostart.set(Some(enabled));
        Ok(())
    }
    fn hide_window(&self, _: &mut gpui_kit::Window) -> bool {
        self.hidden.set(self.hidden.get() + 1);
        true
    }
    fn tray(&self, model: &TrayModel, _: &mut gpui_kit::App) -> bool {
        *self.tray.borrow_mut() = model.clone();
        self.tray_available.get()
    }
}

struct Harness<'a> {
    cx: &'a mut VisualTestContext,
    shell: Entity<Workspace>,
    fake: Rc<Fake>,
    now: Rc<RefCell<Zoned>>,
    tasks: Rc<RefCell<Option<Entity<TaskPanel>>>>,
    vault: TempDir,
    state: TempDir,
}

fn settle(cx: &mut VisualTestContext) {
    // Passos encadeados: leitura em segundo plano, observadores, comandos
    // adiados.
    for _ in 0..4 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    cx.run_until_parked();
}

fn start_time() -> Zoned {
    date(2026, 3, 12)
        .at(10, 0, 0, 0)
        .to_zoned(TimeZone::UTC)
        .unwrap()
}

fn write_notes(dir: &Path, notes: &[(&str, &str)]) {
    for (path, content) in notes {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
}

fn open<'a>(cx: &'a mut TestAppContext, notes: &[(&str, &str)]) -> Harness<'a> {
    let vault = tempfile::tempdir().unwrap();
    write_notes(vault.path(), notes);
    open_in(cx, vault, tempfile::tempdir().unwrap(), Settings::default())
}

fn open_in<'a>(
    cx: &'a mut TestAppContext,
    vault: TempDir,
    state: TempDir,
    settings: Settings,
) -> Harness<'a> {
    // O vigia de arquivos avisa de outra thread.
    cx.executor().allow_parking();
    let fake = Rc::new(Fake::default());
    fake.tray_available.set(true);
    let now = Rc::new(RefCell::new(start_time()));
    let tasks: Rc<RefCell<Option<Entity<TaskPanel>>>> = Rc::default();
    cx.update(|cx| {
        gpui_kit::init(cx);
        app::init(cx, settings, None);
        let clock = now.clone();
        host::set_clock(cx, move || clock.borrow().clone());
        host::set_effects(cx, fake.clone());
        host::set_state_dir(cx, Some(state.path().to_owned()));
        let slot = tasks.clone();
        cx.observe_new::<TaskPanel>(move |_, _, cx| *slot.borrow_mut() = Some(cx.entity()))
            .detach();
    });
    let slot: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::default();
    let out = slot.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *out.borrow_mut() = Some(workspace.clone());
        gpui_kit::base::Root::new(workspace, window, cx)
    });
    let shell = slot.borrow().clone().unwrap();
    let folder = vault.path().to_owned();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&folder, window, cx));
    });
    settle(cx);
    Harness {
        cx,
        shell,
        fake,
        now,
        tasks,
        vault,
        state,
    }
}

impl Harness<'_> {
    fn keys(&mut self, keystrokes: &str) {
        self.cx.simulate_keystrokes(keystrokes);
        settle(self.cx);
    }

    fn type_text(&mut self, text: &str) {
        self.cx.simulate_input(text);
        settle(self.cx);
    }

    /// Avança o relógio e o temporizador juntos, segundo a segundo.
    fn wait(&mut self, seconds: i64) {
        for _ in 0..seconds {
            let next = self
                .now
                .borrow()
                .checked_add(jiff::SignedDuration::from_secs(1))
                .unwrap();
            *self.now.borrow_mut() = next;
            self.cx.executor().advance_clock(Duration::from_secs(1));
            self.cx.run_until_parked();
        }
        settle(self.cx);
    }

    fn view(&mut self, id: &'static str) {
        let shell = self.shell.clone();
        self.cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.open_view(id, window, cx));
        });
        settle(self.cx);
    }

    fn panel(&mut self) -> Entity<TaskPanel> {
        self.view(TASKS_VIEW);
        self.tasks.borrow().clone().unwrap()
    }

    fn visible(&mut self) -> Vec<String> {
        let panel = self.panel();
        self.cx.read(|cx| panel.read(cx).visible())
    }

    fn read(&self, path: &str) -> String {
        std::fs::read_to_string(self.vault.path().join(path)).unwrap()
    }

    fn services(&mut self) -> Services {
        self.cx.update(|_, cx| cx.global::<Services>().clone())
    }

    fn sessions(&self) -> Vec<scriba_core::time::timelog::Session> {
        read_range(self.vault.path(), date(2026, 3, 1), date(2026, 3, 31)).unwrap()
    }

    fn notifications(&mut self) -> Vec<(String, String)> {
        self.cx
            .cx
            .shown_system_notifications()
            .into_iter()
            .map(|n| (n.tag.to_string(), n.title.to_string()))
            .collect()
    }
}

const NOTE: &str = "# Casa\r\n\r\n- [ ] Atrasada [due:: 2026-03-01] #obra\r\n- [ ] Para hoje [due:: 2026-03-12]\r\n- [ ] Depois [due:: 2026-04-01] [priority:: high]\r\n- [ ] Sem data ação\r\n- [x] Já feita [completion:: 2026-03-02]\r\n\r\ntexto que fica\r\n";

#[gpui_kit::test]
fn the_panel_filters_counts_and_searches(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            ("casa.md", NOTE),
            (
                "trabalho/b.md",
                "- [ ] Espera outra [dependsOn:: abc]\n- [ ] Outra [id:: abc]\n",
            ),
        ],
    );
    let panel = h.panel();
    // todas, hoje, próximas, vencidas, sem data, feitas
    assert_eq!(h.cx.read(|cx| panel.read(cx).counts()), [7, 1, 1, 1, 3, 1]);

    for (filter, expected) in [
        (Filter::Today, vec!["Para hoje"]),
        (Filter::Overdue, vec!["Atrasada #obra"]),
        (Filter::Upcoming, vec!["Depois"]),
        (Filter::Done, vec!["Já feita"]),
    ] {
        h.cx.update(|_, cx| panel.update(cx, |panel, cx| panel.set_filter(filter, cx)));
        assert_eq!(h.visible(), expected, "{filter:?}");
    }

    h.cx.update(|_, cx| {
        panel.update(cx, |panel, cx| {
            panel.set_filter(Filter::All, cx);
            panel.set_group_by(GroupBy::Note, cx);
        });
    });
    assert_eq!(h.visible().len(), 7);
    assert_eq!(h.visible()[0], "Atrasada #obra");

    // Uma nota criada por fora entra sozinha.
    write_notes(h.vault.path(), &[("nova.md", "- [ ] Chegou depois\n")]);
    let shell = h.shell.clone();
    h.cx.update(|_, cx| {
        let index = shell.read(cx).index().clone();
        index.update(cx, |index, cx| {
            let path = scriba_core::vault::VaultPath::new("nova.md").unwrap();
            index.note_saved(&path, "- [ ] Chegou depois\n", cx);
        });
    });
    settle(h.cx);
    assert!(h.visible().contains(&"Chegou depois".to_owned()));
}

#[gpui_kit::test]
fn toggling_from_the_keyboard_changes_only_that_line(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[(
            "a.md",
            "intro\r\n- [ ] Regar [due:: 2026-03-12] [repeat:: every week]\r\n- [ ] Outra\r\nfim\r\n",
        )],
    );
    h.view(TASKS_VIEW);
    h.keys("down space");
    assert_eq!(
        h.read("a.md"),
        format!(
            "intro\r\n- [x] Regar [due:: 2026-03-12] [repeat:: every week] [completion:: {TODAY}]\r\n- [ ] Regar [due:: 2026-03-19] [repeat:: every week]\r\n- [ ] Outra\r\nfim\r\n"
        )
    );
}

#[gpui_kit::test]
fn an_open_note_with_unsaved_text_is_edited_in_its_tab(cx: &mut TestAppContext) {
    let settings = Settings {
        autosave: false,
        ..Settings::default()
    };
    let vault = tempfile::tempdir().unwrap();
    write_notes(vault.path(), &[("a.md", "- [ ] Uma\n")]);
    let mut h = open_in(cx, vault, tempfile::tempdir().unwrap(), settings);
    let path = scriba_core::vault::VaultPath::new("a.md").unwrap();
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(h.cx);
    h.keys("ctrl-end");
    h.type_text("ainda não gravado");
    h.view(TASKS_VIEW);
    h.keys("down space");

    let text =
        h.cx.update(|_, cx| shell.read(cx).read_note(&path, cx).unwrap());
    assert_eq!(
        text,
        format!("- [x] Uma [completion:: {TODAY}]\nainda não gravado")
    );
    // No salvamento manual, o que o usuário não gravou continua só na aba.
    assert_eq!(h.read("a.md"), "- [ ] Uma\n");
}

#[gpui_kit::test]
fn a_line_changed_elsewhere_is_not_overwritten(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Uma\n")]);
    h.view(TASKS_VIEW);
    h.keys("down");
    write_notes(h.vault.path(), &[("a.md", "- [ ] Uma, mudada por fora\n")]);
    h.keys("space");
    assert_eq!(h.read("a.md"), "- [ ] Uma, mudada por fora\n");
}

#[gpui_kit::test]
fn the_description_is_edited_in_place(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Velho [due:: 2026-03-20]\n")]);
    h.view(TASKS_VIEW);
    h.keys("down e ctrl-a");
    h.type_text("Novo com espaço e d s");
    h.keys("enter");
    assert_eq!(
        h.read("a.md"),
        "- [ ] Novo com espaço e d s [due:: 2026-03-20]\n"
    );

    // Escape desiste.
    h.keys("e ctrl-a");
    h.type_text("descartado");
    h.keys("escape");
    assert_eq!(
        h.read("a.md"),
        "- [ ] Novo com espaço e d s [due:: 2026-03-20]\n"
    );
}

#[gpui_kit::test]
fn the_date_editor_saves_only_what_changed(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Tarefa 📅 2026-03-20\n")]);
    let panel = h.panel();
    h.keys("down d");
    assert!(h.cx.read(|cx| panel.read(cx).is_editing_dates()));
    // Sem mudar nada, o arquivo não é reescrito (os emoji ficam).
    h.keys("ctrl-enter");
    assert_eq!(h.read("a.md"), "- [ ] Tarefa 📅 2026-03-20\n");
    h.keys("d escape");
    assert!(!h.cx.read(|cx| panel.read(cx).is_editing_dates()));

    // Mudou a prioridade: a linha passa para Dataview (D44).
    h.keys("d");
    let high = h.cx.debug_bounds("task-priority-4").expect("botão");
    h.cx.simulate_click(high.center(), Modifiers::none());
    settle(h.cx);
    h.keys("ctrl-enter");
    assert!(!h.cx.read(|cx| panel.read(cx).is_editing_dates()));
    assert_eq!(
        h.read("a.md"),
        "- [ ] Tarefa [due:: 2026-03-20] [priority:: high]
"
    );
}

#[gpui_kit::test]
fn tracking_gives_the_task_an_id_and_logs_the_session(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Escrever relatório #docs\n")]);
    h.view(TASKS_VIEW);
    h.keys("down s");
    let line = h.read("a.md");
    let id = line
        .split_once("[id:: ")
        .and_then(|(_, rest)| rest.split_once(']'))
        .map(|(id, _)| id.to_owned())
        .expect("a tarefa ganhou um id");
    let running = load_running(h.vault.path()).unwrap().unwrap();
    assert_eq!(running.task.as_deref(), Some(id.as_str()));

    h.wait(90);
    let services = h.services();
    let now = h.now.borrow().clone();
    assert_eq!(h.cx.read(|cx| services.tracker.read(cx).elapsed(&now)), 90);
    // O sinal de vida avança enquanto conta.
    let alive = load_running(h.vault.path()).unwrap().unwrap().last_alive;
    assert!(alive.seconds_since(running.start) >= 30);
    assert!(h.fake.tray.borrow().items.iter().any(|item| {
        item.command == TrayCommand::ToggleTimer && item.label.contains("Escrever relatório")
    }));

    h.keys("s");
    assert!(load_running(h.vault.path()).unwrap().is_none());
    let sessions = h.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].task.as_deref(), Some(id.as_str()));
    assert_eq!(sessions[0].end.seconds_since(sessions[0].start), 90);
    assert_eq!(h.cx.read(|cx| services.tracker.read(cx).total(&id)), 90);
}

#[gpui_kit::test]
fn an_unfinished_session_is_asked_about_and_not_closed_at_now(cx: &mut TestAppContext) {
    let vault = tempfile::tempdir().unwrap();
    write_notes(vault.path(), &[("a.md", "- [ ] Antiga [id:: t1]\n")]);
    let before = date(2026, 3, 11)
        .at(18, 0, 0, 0)
        .to_zoned(TimeZone::UTC)
        .unwrap();
    let mut old = RunningSession::start(Stamp::from_zoned(&before), Some("t1".into()));
    let alive = before
        .checked_add(jiff::SignedDuration::from_mins(20))
        .unwrap();
    old.heartbeat(Stamp::from_zoned(&alive));
    save_running(vault.path(), &old).unwrap();

    let mut h = open_in(cx, vault, tempfile::tempdir().unwrap(), Settings::default());
    let services = h.services();
    assert!(h.cx.update(|window, cx| window.has_active_dialog(cx)));
    assert!(h.cx.read(|cx| services.tracker.read(cx).unfinished().is_some()));
    assert!(h.sessions().is_empty());
    h.cx.update(|window, cx| {
        views::resolve_unfinished(scriba_app::views::tracking::Resume::Close, window, cx);
    });
    settle(h.cx);
    let sessions = h.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].end.seconds_since(sessions[0].start), 20 * 60);
    assert!(load_running(h.vault.path()).unwrap().is_none());
}

#[gpui_kit::test]
fn a_pomodoro_focus_notifies_logs_and_survives_restart(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Focar [id:: f1]\n")]);
    h.view(TIMERS_VIEW);
    let services = h.services();
    h.cx.update(|_, cx| {
        services.timers.update(cx, |timers, cx| {
            let mut config = timers.pomodoro().config();
            config.focus_minutes = 2;
            timers.configure(config, true, cx);
            timers.set_task(Some("f1".into()), Some("a.md".into()), cx);
            timers.start(cx);
        });
    });
    settle(h.cx);
    h.wait(121);
    assert!(h.notifications().iter().any(|(tag, _)| tag == "pomodoro"));
    assert_eq!(h.fake.sounds.get(), 1);
    let sessions = h.sessions();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].task.as_deref(), Some("f1"));
    assert_eq!(sessions[0].end.seconds_since(sessions[0].start), 120);
    // O foco entra no total da tarefa sem reabrir o vault.
    assert_eq!(h.cx.read(|cx| services.tracker.read(cx).total("f1")), 120);
    // A configuração foi para as configurações do app.
    let saved =
        h.cx.update(|_, cx| app::settings(cx).unknown.get("pomodoro").cloned());
    assert_eq!(saved.unwrap()["focus"], 2);
    let state = std::fs::read_to_string(h.state.path().join("timers.json")).unwrap();
    assert!(state.contains("pomodoro"));
}

#[gpui_kit::test]
fn countdowns_fire_once_and_the_stopwatch_is_kept(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    h.view(TIMERS_VIEW);
    let services = h.services();
    h.cx.update(|_, cx| {
        services.timers.update(cx, |timers, cx| {
            timers.add_countdown(5, Some("chá".into()), cx);
            timers.toggle_stopwatch(cx);
        });
    });
    settle(h.cx);
    h.wait(12);
    let fired = h
        .notifications()
        .into_iter()
        .filter(|(tag, _)| tag.starts_with("countdown:"))
        .count();
    assert_eq!(fired, 1);
    h.cx.update(|_, cx| {
        services.timers.update(cx, |timers, cx| timers.load(cx));
    });
    let now = h.now.borrow().timestamp();
    let (countdowns, stopwatch) = h.cx.read(|cx| {
        let timers = services.timers.read(cx);
        (
            timers.countdowns().len(),
            timers.stopwatch().elapsed_seconds(now),
        )
    });
    assert_eq!((countdowns, stopwatch), (1, 12));
}

fn alarm_note(at: &str) -> String {
    format!("---\ntype: alarm\nstart: {at}\n---\n")
}

#[gpui_kit::test]
fn an_alarm_notifies_with_snooze_actions(cx: &mut TestAppContext) {
    let note = alarm_note("2026-03-12 10:01");
    let mut h = open(cx, &[("Eventos/Remédio.md", &note)]);
    assert!(h.notifications().is_empty());
    h.wait(65);
    assert_eq!(
        h.notifications(),
        [("alarm:0".to_owned(), "Remédio".to_owned())]
    );
    assert_eq!(h.fake.sounds.get(), 1);
    let actions: Vec<String> = h.cx.cx.shown_system_notifications()[0]
        .actions
        .iter()
        .map(|action| action.id.to_string())
        .collect();
    assert_eq!(actions, ["snooze5", "snooze10", "snooze15", "dismiss"]);

    h.cx.cx
        .simulate_system_notification_response(SystemNotificationResponse {
            tag: "alarm:0".into(),
            action_id: Some("snooze5".into()),
        });
    settle(h.cx);
    let services = h.services();
    let now = h.now.borrow().clone();
    assert!(h.cx.read(|cx| services.alarms.read(cx).pending(&now).is_empty()));

    h.wait(5 * 60 + 5);
    assert_eq!(h.notifications().len(), 2);
    h.cx.cx
        .simulate_system_notification_response(SystemNotificationResponse {
            tag: "alarm:0".into(),
            action_id: Some("dismiss".into()),
        });
    settle(h.cx);
    let now = h.now.borrow().clone();
    assert!(h.cx.read(|cx| services.alarms.read(cx).pending(&now).is_empty()));
}

#[gpui_kit::test]
fn alarms_missed_while_closed_are_shown_on_open(cx: &mut TestAppContext) {
    // Primeira abertura: só grava até onde conferiu.
    let vault = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    write_notes(
        vault.path(),
        &[("Eventos/Reunião.md", &alarm_note("2026-03-12 11:00"))],
    );
    let h = open_in(cx, vault, state, Settings::default());
    let (vault, state) = (h.vault, h.state);
    let file = std::fs::read_dir(state.path())
        .unwrap()
        .flatten()
        .find(|entry| entry.file_name().to_string_lossy().starts_with("alarms-"));
    assert!(file.is_some(), "o estado é gravado mesmo sem disparo");

    // Segunda abertura, depois da hora do alarme.
    let mut again = cx.new_app();
    let mut h = open_late(&mut again, vault, state);
    let services = h.services();
    let now = h.now.borrow().clone();
    let pending = h.cx.read(|cx| services.alarms.read(cx).pending(&now));
    assert_eq!(pending.len(), 1);
    assert!(pending[0].missed);
    assert_eq!(h.notifications().len(), 1);
}

fn open_late<'a>(cx: &'a mut TestAppContext, vault: TempDir, state: TempDir) -> Harness<'a> {
    cx.executor().allow_parking();
    let fake = Rc::new(Fake::default());
    let late = start_time()
        .checked_add(jiff::SignedDuration::from_hours(3))
        .unwrap();
    let now = Rc::new(RefCell::new(late));
    cx.update(|cx| {
        gpui_kit::init(cx);
        app::init(cx, Settings::default(), None);
        let clock = now.clone();
        host::set_clock(cx, move || clock.borrow().clone());
        host::set_effects(cx, fake.clone());
        host::set_state_dir(cx, Some(state.path().to_owned()));
    });
    let slot: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::default();
    let out = slot.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *out.borrow_mut() = Some(workspace.clone());
        gpui_kit::base::Root::new(workspace, window, cx)
    });
    let shell = slot.borrow().clone().unwrap();
    let folder = vault.path().to_owned();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&folder, window, cx));
    });
    settle(cx);
    Harness {
        cx,
        shell,
        fake,
        now,
        tasks: Rc::default(),
        vault,
        state,
    }
}

#[gpui_kit::test]
fn a_new_alarm_is_a_note_in_the_events_folder(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("Eventos/Tomar água.md", "não sobrescrever\n")]);
    let shell = h.shell.clone();
    let at = date(2026, 3, 13).at(8, 30, 0, 0);
    let path = h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            views::alarms::create_alarm(shell, "Tomar água", at, window, cx).unwrap()
        })
    });
    settle(h.cx);
    assert_eq!(path.as_str(), "Eventos/Tomar água 2.md");
    assert_eq!(h.read("Eventos/Tomar água.md"), "não sobrescrever\n");
    let event = scriba_core::time::events::Event::from_note(&h.read(path.as_str()))
        .unwrap()
        .unwrap();
    assert_eq!(event.start.to_string(), "2026-03-13T08:30");
    h.view(TIMERS_VIEW);
    let services = h.services();
    let now = h.now.borrow().clone();
    assert!(h.cx.read(|cx| services.alarms.read(cx).next(&now).is_some()));
}

#[gpui_kit::test]
fn the_new_alarm_dialog_creates_the_note(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    h.cx.update(|window, cx| {
        scriba_app::views::timers_panel::new_alarm_dialog(
            String::new(),
            Some(date(2026, 3, 20)),
            window,
            cx,
        );
    });
    settle(h.cx);
    h.type_text("Ligar para a mãe: urgente?");
    h.keys("enter");
    let text = h.read("Eventos/Ligar para a mãe- urgente-.md");
    assert!(text.contains("type: alarm"), "{text}");
    // A próxima hora cheia.
    assert!(text.contains("start: 2026-03-20T11:00"), "{text}");
}

#[gpui_kit::test]
fn closing_hides_to_the_tray_only_when_asked(cx: &mut TestAppContext) {
    let settings = Settings {
        run_in_background: true,
        ..Settings::default()
    };
    let vault = tempfile::tempdir().unwrap();
    let h = open_in(cx, vault, tempfile::tempdir().unwrap(), settings);
    assert!(!h.cx.simulate_close());
    assert_eq!(h.fake.hidden.get(), 1);
    assert_eq!(h.fake.autostart.get(), None);

    h.cx.update(|_, cx| {
        app::update_settings(cx, |settings| {
            settings.run_in_background = false;
            settings.start_with_system = true;
        });
    });
    settle(h.cx);
    assert_eq!(h.fake.autostart.get(), Some(true));
    assert!(h.cx.simulate_close());
    assert_eq!(h.fake.hidden.get(), 1);
}

#[gpui_kit::test]
fn the_csv_of_the_period_is_exported(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] Medir [id:: m1]\n")]);
    h.view(TASKS_VIEW);
    h.keys("down s");
    h.wait(60);
    h.keys("s");
    let slot: Rc<RefCell<Option<Entity<views::report_view::ReportView>>>> = Rc::default();
    let out = slot.clone();
    h.cx.update(|_, cx| {
        cx.observe_new::<views::report_view::ReportView>(move |_, _, cx| {
            *out.borrow_mut() = Some(cx.entity());
        })
        .detach();
    });
    h.view(views::REPORT_VIEW);
    let report = slot.borrow().clone().unwrap();
    let (seconds, [by_task, by_note, _]) = h.cx.read(|cx| report.read(cx).summary(cx));
    assert_eq!(seconds, 60);
    assert_eq!(by_task[0].name.as_ref(), "Medir");
    assert_eq!(by_note[0].name.as_ref(), "a");

    let target = h.vault.path().join("saida.csv");
    h.cx.update(|window, cx| report.update(cx, |report, cx| report.export(window, cx)));
    let chosen = target.clone();
    h.cx.cx.simulate_new_path_selection(|_| Some(chosen));
    settle(h.cx);
    let csv = std::fs::read_to_string(target).unwrap();
    assert!(csv.contains("m1"), "{csv}");
}

#[gpui_kit::test]
fn the_timers_panel_builds_with_pending_work(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] x\n")]);
    let seen: Rc<Cell<bool>> = Rc::default();
    let flag = seen.clone();
    h.cx.update(|_, cx| {
        cx.observe_new::<TimersPanel>(move |_, _, _| flag.set(true))
            .detach();
    });
    h.view(TIMERS_VIEW);
    assert!(seen.get());
}
