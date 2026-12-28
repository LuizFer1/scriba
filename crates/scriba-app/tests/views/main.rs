//! As vistas de funcionalidades na janela de verdade, sobre um vault
//! temporário, com relógio manual e efeitos de sistema falsos.

use gpui_kit::component::WindowExt as _;
use gpui_kit::{
    AppContext as _, Bounds, Entity, Modifiers, MouseButton, Pixels, Point,
    SystemNotificationResponse, TestAppContext, VisualTestContext, point, px,
};
use jiff::civil::date;
use jiff::tz::TimeZone;
use jiff::{ToSpan as _, Zoned};
use scriba_app::app;
use scriba_app::settings::{LanguageChoice, Settings};
use scriba_app::views::host::{self, Effects, TrayModel};
use scriba_app::views::{
    self, CALENDAR_VIEW, GRAPH_VIEW, REPORT_VIEW, TASKS_VIEW, TIMERS_VIEW, vault_scan,
};
use scriba_app::workspace::Workspace;
use scriba_core::vault::VaultPath;
use scriba_features::time::Stamp;
use scriba_features::time::timelog::{Session, append_session, read_range};
use scriba_plugin_calendar::calendar::CalendarView;
use scriba_plugin_graph::graph::GraphView;
use scriba_plugin_tasks::task_panel::TaskPanel;
use scriba_plugin_timers::timers;
use scriba_plugin_timers::timers_panel::TimersPanel;
use scriba_plugin_tracking::tracking;
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;
use tempfile::TempDir;

/// Quinta-feira.
const TODAY: &str = "2026-03-12";

/// Os serviços de todas as features, para os testes chegarem a eles.
struct Services {
    scan: Entity<vault_scan::VaultScan>,
    tracker: Entity<tracking::Tracker>,
    timers: Entity<timers::Timers>,
    alarms: Entity<scriba_plugin_timers::alarms::Alarms>,
}

#[derive(Default)]
struct Fake {
    sounds: Cell<usize>,
    hidden: Cell<usize>,
    shown: Cell<usize>,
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
    fn show_window(&self, _: &mut gpui_kit::Window) {
        self.shown.set(self.shown.get() + 1);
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
    calendar: Rc<RefCell<Option<Entity<CalendarView>>>>,
    graph: Rc<RefCell<Option<Entity<GraphView>>>>,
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
    mut settings: Settings,
) -> Harness<'a> {
    // O vigia de arquivos avisa de outra thread.
    cx.executor().allow_parking();
    // O idioma é do processo inteiro: o do sistema mudaria os outros testes.
    settings.appearance.language = LanguageChoice::PtBr;
    let fake = Rc::new(Fake::default());
    fake.tray_available.set(true);
    let now = Rc::new(RefCell::new(start_time()));
    let tasks: Rc<RefCell<Option<Entity<TaskPanel>>>> = Rc::default();
    let calendar: Rc<RefCell<Option<Entity<CalendarView>>>> = Rc::default();
    let graph: Rc<RefCell<Option<Entity<GraphView>>>> = Rc::default();
    cx.update(|cx| {
        gpui_kit::init(cx);
        scriba_app::init(cx, settings, None);
        let clock = now.clone();
        host::set_clock(cx, move || clock.borrow().clone());
        host::set_effects(cx, fake.clone());
        host::set_state_dir(cx, Some(state.path().to_owned()));
        let slot = tasks.clone();
        cx.observe_new::<TaskPanel>(move |_, _, cx| *slot.borrow_mut() = Some(cx.entity()))
            .detach();
        let slot = calendar.clone();
        cx.observe_new::<CalendarView>(move |_, _, cx| *slot.borrow_mut() = Some(cx.entity()))
            .detach();
        let slot = graph.clone();
        cx.observe_new::<GraphView>(move |_, _, cx| *slot.borrow_mut() = Some(cx.entity()))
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
        calendar,
        graph,
        vault,
        state,
    }
}

impl Harness<'_> {
    fn keys(&mut self, keystrokes: &str) {
        self.cx.simulate_keystrokes(keystrokes);
        settle(self.cx);
    }

    fn click(&mut self, selector: &'static str) {
        let bounds = self.cx.debug_bounds(selector).expect(selector);
        self.cx.simulate_click(bounds.center(), Modifiers::none());
        settle(self.cx);
    }

    fn calendar(&mut self) -> Entity<CalendarView> {
        self.view(CALENDAR_VIEW);
        self.calendar.borrow().clone().unwrap()
    }

    fn graph(&mut self) -> Entity<GraphView> {
        self.view(GRAPH_VIEW);
        self.graph.borrow().clone().unwrap()
    }

    /// Os rótulos dos nós mostrados, em ordem alfabética.
    fn nodes(&mut self) -> Vec<String> {
        let graph = self.graph.borrow().clone().unwrap();
        let mut labels: Vec<String> = self.cx.read(|cx| {
            let data = graph.read(cx).data();
            data.nodes.iter().map(|node| node.label.clone()).collect()
        });
        labels.sort();
        labels
    }

    /// Onde o nó de rótulo `label` está na janela.
    fn node(&mut self, label: &str) -> Point<Pixels> {
        let graph = self.graph.borrow().clone().unwrap();
        self.cx.read(|cx| {
            let graph = graph.read(cx);
            let node = graph
                .data()
                .nodes
                .iter()
                .position(|node| node.label == label)
                .expect(label);
            graph.node_on_screen(node).unwrap()
        })
    }

    fn titles(&mut self, day: i8) -> Vec<String> {
        let calendar = self.calendar();
        self.cx.read(|cx| {
            calendar
                .read(cx)
                .items(date(2026, 3, day))
                .iter()
                .map(|item| item.title.to_string())
                .collect()
        })
    }

    fn bounds(&mut self, selector: &str) -> Bounds<Pixels> {
        let name: &'static str = Box::leak(selector.to_owned().into_boxed_str());
        self.cx.debug_bounds(name).expect(name)
    }

    fn drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        let (button, none) = (MouseButton::Left, Modifiers::none());
        self.cx.simulate_mouse_down(from, button, none);
        settle(self.cx);
        self.cx.simulate_mouse_move(to, button, none);
        settle(self.cx);
        self.cx.simulate_mouse_up(to, button, none);
        settle(self.cx);
    }

    fn shift_drag(&mut self, from: Point<Pixels>, to: Point<Pixels>) {
        let (button, shift) = (MouseButton::Left, Modifiers::shift());
        self.cx.simulate_mouse_down(from, button, shift);
        settle(self.cx);
        self.cx.simulate_mouse_move(to, button, shift);
        settle(self.cx);
        self.cx.simulate_mouse_up(to, button, shift);
        settle(self.cx);
    }

    /// Abre o menu do botão direito em `at` e escolhe o item `item` (do 1 em
    /// diante) pelo teclado.
    fn menu(&mut self, at: Point<Pixels>, item: usize) {
        let (button, none) = (MouseButton::Right, Modifiers::none());
        self.cx.simulate_mouse_down(at, button, none);
        self.cx.simulate_mouse_up(at, button, none);
        settle(self.cx);
        for _ in 0..item {
            self.keys("down");
        }
        self.keys("enter");
    }

    /// O ponto da hora `hour` na coluna do dia, na grade da semana.
    fn at(&mut self, day: i8, hour: f32) -> Point<Pixels> {
        let column = self.bounds(&format!("cal-column-2026-03-{day:02}"));
        point(column.center().x, column.top() + px(hour * 56.))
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
        self.cx.update(|_, cx| Services {
            scan: vault_scan::shared(cx),
            tracker: tracking::shared(cx),
            timers: timers::shared(cx),
            alarms: scriba_plugin_timers::alarms::shared(cx),
        })
    }

    fn sessions(&self) -> Vec<scriba_features::time::timelog::Session> {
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
mod alarms;
mod bases;
mod calendar;
mod draw;
mod draw_export;
mod draw_history;
mod draw_links;
mod draw_new;
mod draw_text;
mod draw_tools;
mod graph;
mod plugins;
mod report_sessions;
mod scan;
mod tasks;
mod time;
