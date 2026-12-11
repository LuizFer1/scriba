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
use scriba_app::settings::Settings;
use scriba_app::views::calendar::CalendarView;
use scriba_app::views::graph::{GraphView, LinkPreview, Mode as GraphMode};
use scriba_app::views::host::{self, Effects, TrayModel};
use scriba_app::views::task_panel::TaskPanel;
use scriba_app::views::timers_panel::TimersPanel;
use scriba_app::views::{
    self, CALENDAR_VIEW, GRAPH_VIEW, REPORT_VIEW, Services, TASKS_VIEW, TIMERS_VIEW,
};
use scriba_app::workspace::Workspace;
use scriba_core::time::Stamp;
use scriba_core::time::timelog::{Session, append_session, read_range};
use scriba_core::vault::VaultPath;
use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;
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
    settings: Settings,
) -> Harness<'a> {
    // O vigia de arquivos avisa de outra thread.
    cx.executor().allow_parking();
    let fake = Rc::new(Fake::default());
    fake.tray_available.set(true);
    let now = Rc::new(RefCell::new(start_time()));
    let tasks: Rc<RefCell<Option<Entity<TaskPanel>>>> = Rc::default();
    let calendar: Rc<RefCell<Option<Entity<CalendarView>>>> = Rc::default();
    let graph: Rc<RefCell<Option<Entity<GraphView>>>> = Rc::default();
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
        point(column.center().x, column.top() + px(hour * 44.))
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

mod tasks;
mod time;

const MEETING: &str = "---\ntype: event\nstart: 2026-03-12T09:00\nend: 2026-03-12T10:00\n\
                       location: Sala 2\nextra: [a, b]\n---\n# Pauta\n\ncorpo\n";

#[gpui_kit::test]
fn the_calendar_shows_events_alarms_and_dated_tasks(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            (
                "Eventos/Academia.md",
                "---\ntype: event\nstart: 2026-03-05T07:00\nrepeat: weekly\n---\n",
            ),
            (
                "Eventos/Remédio.md",
                "---\ntype: alarm\nstart: 2026-03-13T08:00\n---\n",
            ),
            (
                "a.md",
                "- [ ] Pagar [due:: 2026-03-12] [scheduled:: 2026-03-13]\n- [-] Fora [due:: 2026-03-12]\n",
            ),
        ],
    );
    assert_eq!(h.titles(12), ["Pagar", "Academia"]);
    assert_eq!(h.titles(13), ["Pagar", "Remédio"]);
    assert_eq!(h.titles(19), ["Academia"]);

    // Concluir pela caixa do calendário.
    h.click("cal-check-2026-03-12-0");
    assert!(
        h.read("a.md").starts_with("- [x] Pagar"),
        "{}",
        h.read("a.md")
    );
}

#[gpui_kit::test]
fn the_event_dialog_takes_the_keys_of_the_calendar_shortcuts(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    let calendar = h.calendar();
    let state = |h: &mut Harness| {
        h.cx.read(|cx| {
            let calendar = calendar.read(cx);
            (calendar.mode(), calendar.cursor())
        })
    };
    let before = state(&mut h);
    h.keys("n");
    h.type_text("tmwdno ");
    h.keys("left");
    h.type_text("x");
    h.keys("right up down");
    assert_eq!(state(&mut h), before);

    let all_day = h.bounds("event-all-day");
    h.cx.simulate_click(
        point(all_day.left() + px(8.), all_day.center().y),
        Modifiers::none(),
    );
    settle(h.cx);
    h.click("event-start-time");
    h.keys("ctrl-a");
    h.type_text("1415");
    h.keys("left left");
    h.type_text(":");
    h.click("event-end-time");
    h.keys("ctrl-a");
    h.type_text("15:00");
    h.keys("enter");
    let note = h.read("Eventos/tmwdnox.md");
    assert!(note.contains("14:15") && note.contains("15:00"), "{note}");
    assert_eq!(state(&mut h), before);
}

#[gpui_kit::test]
fn a_click_or_a_drag_on_the_month_creates_an_event(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    h.calendar();
    h.click("cal-day-2026-03-20");
    h.type_text("Feriado");
    h.keys("enter");
    assert_eq!(
        h.read("Eventos/Feriado.md"),
        "---\ntype: event\nstart: 2026-03-20\n---\n"
    );
    assert_eq!(h.titles(20), ["Feriado"]);

    let from = h.bounds("cal-day-2026-03-25").center();
    let to = h.bounds("cal-day-2026-03-27").center();
    h.drag(from, to);
    h.type_text("Viagem");
    h.keys("enter");
    assert_eq!(
        h.read("Eventos/Viagem.md"),
        "---\ntype: event\nstart: 2026-03-25\nend: 2026-03-27\n---\n"
    );
    assert_eq!(h.titles(26), ["Viagem"]);

    // Escape desiste sem criar nada.
    h.click("cal-day-2026-03-02");
    h.type_text("Nada");
    h.keys("escape");
    assert!(!h.vault.path().join("Eventos/Nada.md").exists());
}

#[gpui_kit::test]
fn dragging_in_the_week_moves_and_resizes_keeping_the_note(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("Eventos/Reunião.md", MEETING)]);
    h.calendar();
    h.keys("w");
    // Um dia adiante e uma hora e quinze depois.
    let grab = h.at(12, 9.5);
    let drop = h.at(13, 10.75);
    h.drag(grab, drop);
    assert_eq!(
        h.read("Eventos/Reunião.md"),
        MEETING
            .replace("start: 2026-03-12T09:00", "start: 2026-03-13T10:15")
            .replace("end: 2026-03-12T10:00", "end: 2026-03-13T11:15")
    );

    let bottom = h.bounds("cal-resize-end-2026-03-13-0").center();
    h.drag(bottom, point(bottom.x, bottom.y + px(44.)));
    assert!(
        h.read("Eventos/Reunião.md")
            .contains("end: 2026-03-13T12:15")
    );

    let top = h.bounds("cal-resize-start-2026-03-13-0").center();
    h.drag(top, point(top.x, top.y - px(22.)));
    let text = h.read("Eventos/Reunião.md");
    assert!(text.contains("start: 2026-03-13T09:45"), "{text}");
    assert!(text.contains("end: 2026-03-13T12:15"), "{text}");
}

#[gpui_kit::test]
fn a_time_range_dragged_in_the_week_becomes_a_new_event(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    h.calendar();
    h.keys("w");
    let from = h.at(12, 13.0);
    let to = h.at(12, 14.5);
    h.drag(from, to);
    h.type_text("Revisão");
    h.keys("enter");
    assert_eq!(
        h.read("Eventos/Revisão.md"),
        "---\ntype: event\nstart: 2026-03-12T13:00\nend: 2026-03-12T14:30\n---\n"
    );
}

#[gpui_kit::test]
fn the_keyboard_selects_moves_and_resizes(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            ("Eventos/Reunião.md", MEETING),
            ("a.md", "- [ ] Pagar [due:: 2026-03-12]\n"),
        ],
    );
    let calendar = h.calendar();
    // A tarefa não tem hora: vem primeiro.
    h.keys("tab space");
    assert!(h.read("a.md").starts_with("- [x] Pagar"));
    h.keys("tab alt-down alt-shift-down alt-shift-down");
    let text = h.read("Eventos/Reunião.md");
    assert!(text.contains("start: 2026-03-12T09:15"), "{text}");
    assert!(text.contains("end: 2026-03-12T10:45"), "{text}");
    h.keys("alt-right");
    assert!(
        h.read("Eventos/Reunião.md")
            .contains("start: 2026-03-13T09:15")
    );
    assert_eq!(
        h.cx.read(|cx| calendar.read(cx).cursor()),
        date(2026, 3, 13)
    );

    // Navegação.
    h.keys("pagedown");
    assert_eq!(
        h.cx.read(|cx| calendar.read(cx).cursor()),
        date(2026, 4, 13)
    );
    h.keys("t d right");
    assert_eq!(
        h.cx.read(|cx| calendar.read(cx).cursor()),
        date(2026, 3, 13)
    );
    assert_eq!(
        h.cx.read(|cx| calendar.read(cx).range()),
        (date(2026, 3, 13), date(2026, 3, 13))
    );
}

#[gpui_kit::test]
fn editing_a_series_says_so_and_can_rename_the_note(cx: &mut TestAppContext) {
    let note = "---\ntype: event\nstart: 2026-03-05T07:00\nrepeat: weekly\n---\ncorpo\n";
    let mut h = open(
        cx,
        &[
            ("Eventos/Academia.md", note),
            ("diario.md", "Ver [[Academia]].\n"),
        ],
    );
    h.calendar();
    // A ocorrência do dia 12 edita a série.
    h.click("cal-item-2026-03-12-0");
    assert!(h.cx.debug_bounds("event-series").is_some());
    h.keys("ctrl-a");
    h.type_text("Natação");
    h.keys("enter");
    assert!(!h.vault.path().join("Eventos/Academia.md").exists());
    // Nada mudou além do nome.
    assert_eq!(h.read("Eventos/Natação.md"), note);
    assert_eq!(h.read("diario.md"), "Ver [[Natação]].\n");
}

#[gpui_kit::test]
fn the_event_dialog_refuses_bad_times(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("Eventos/Reunião.md", MEETING)]);
    h.calendar();
    h.click("cal-item-2026-03-12-0");
    h.click("event-end-time");
    h.keys("ctrl-a");
    h.type_text("08:00");
    h.keys("enter");
    assert!(h.cx.debug_bounds("event-error").is_some());
    assert_eq!(h.read("Eventos/Reunião.md"), MEETING);
}

#[gpui_kit::test]
fn week_start_comes_from_the_settings(cx: &mut TestAppContext) {
    let mut h = open(cx, &[]);
    let calendar = h.calendar();
    h.keys("w");
    assert_eq!(
        h.cx.read(|cx| calendar.read(cx).range()),
        (date(2026, 3, 9), date(2026, 3, 15))
    );
    h.click("cal-options");
    h.click("cal-sunday");
    assert_eq!(
        h.cx.read(|cx| calendar.read(cx).range()),
        (date(2026, 3, 8), date(2026, 3, 14))
    );
}

const LINKED: &[(&str, &str)] = &[
    ("Casa.md", "# Casa\n\n[[Obra]] e [[Sumida]] #lar\n"),
    ("projetos/Obra.md", "[[Orçamento]]\n"),
    ("projetos/Orçamento.md", "valores\n"),
    ("Solta.md", "sem ligações\n"),
];

#[gpui_kit::test]
fn the_notes_graph_filters_goes_local_and_opens_a_note(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        let path = VaultPath::new("projetos/Obra.md").unwrap();
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(h.cx);
    let graph = h.graph();
    assert_eq!(h.nodes(), ["Casa", "Obra", "Orçamento", "Solta", "Sumida"]);
    assert!(h.cx.read(|cx| graph.read(cx).is_idle()));
    assert_eq!(h.cx.read(|cx| graph.read(cx).data().edges.len()), 3);

    h.click("graph-ghosts");
    assert_eq!(h.nodes(), ["Casa", "Obra", "Orçamento", "Solta"]);

    // Um salto em volta da nota que estava aberta.
    h.click("graph-local");
    assert_eq!(h.nodes(), ["Casa", "Obra", "Orçamento"]);
    h.cx.update(|_, cx| graph.update(cx, |graph, cx| graph.set_local(false, 1, cx)));
    settle(h.cx);
    assert_eq!(h.nodes().len(), 4);

    let at = h.node("Solta");
    h.cx.simulate_click(at, Modifiers::none());
    settle(h.cx);
    let open = h.cx.read(|cx| shell.read(cx).active_path());
    assert_eq!(open.unwrap().as_str(), "Solta.md");
}

#[gpui_kit::test]
fn zoom_pan_and_dragged_nodes_stay_and_are_remembered(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    let before = h.cx.read(|cx| graph.read(cx).camera());
    h.keys("+");
    let zoomed = h.cx.read(|cx| graph.read(cx).camera());
    assert!(zoomed.zoom > before.zoom);
    h.keys("left");
    assert!(h.cx.read(|cx| graph.read(cx).camera()).center[0] < zoomed.center[0]);
    h.keys("0");
    assert_eq!(h.cx.read(|cx| graph.read(cx).camera()), before);

    let from = h.node("Solta");
    let to = from + point(px(60.), px(40.));
    h.drag(from, to);
    let at = h.node("Solta");
    assert!(
        (at.x - to.x).abs() < px(1.) && (at.y - to.y).abs() < px(1.),
        "{at:?} {to:?}"
    );
    // O arrasto move sem prender, e o lugar é guardado.
    let saved = h.read(".scriba/graph/notes.json");
    assert!(saved.contains(r#""Solta.md":{"#) && !saved.contains("pinned"));
    // As notas não mudam por causa do grafo.
    assert_eq!(h.read("Solta.md"), "sem ligações\n");

    // Prender e soltar é pelo menu do botão direito.
    let pinned = |h: &mut Harness| h.read(".scriba/graph/notes.json").contains("pinned");
    let at = h.node("Solta");
    h.menu(at, 1);
    assert!(pinned(&mut h));
    // Depois do menu, os atalhos do grafo continuam valendo.
    h.keys("u");
    assert!(!pinned(&mut h));
    let at = h.node("Solta");
    h.menu(at, 1);
    assert!(pinned(&mut h));
    let at = h.node("Solta");
    h.menu(at, 1);
    assert!(!pinned(&mut h));

    h.keys("u");
    assert!(!h.read(".scriba/graph/notes.json").contains("pinned"));
}

const FILTER_FIELDS: [&str; 3] = [
    "graph-field-search",
    "graph-field-tag",
    "graph-field-folder",
];

#[gpui_kit::test]
fn the_graph_filters_take_every_character_the_shortcuts_use(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    for (index, selector) in FILTER_FIELDS.into_iter().enumerate() {
        let field =
            h.cx.read(|cx| graph.read(cx).filter_fields()[index].clone());
        let state = |h: &mut Harness| {
            h.cx.read(|cx| {
                let field = field.read(cx);
                (field.value().to_string(), field.cursor())
            })
        };
        h.click(selector);
        h.type_text("lunt0+=-");
        assert_eq!(state(&mut h), ("lunt0+=-".to_owned(), 8), "{selector}");

        let camera = h.cx.read(|cx| graph.read(cx).camera());
        h.keys("left left");
        assert_eq!(state(&mut h).1, 6, "{selector}");
        h.keys("right");
        assert_eq!(state(&mut h).1, 7, "{selector}");
        h.keys("up down");
        h.cx.read(|cx| {
            let graph = graph.read(cx);
            assert_eq!(graph.camera(), camera, "{selector}");
            assert_eq!(graph.mode(), GraphMode::Notes);
            assert!(!graph.local());
        });
        h.keys("ctrl-a backspace");
        assert_eq!(state(&mut h).0, "", "{selector}");

        // Escape devolve o foco ao grafo: a mesma tecla volta a ser atalho.
        h.keys("escape t");
        assert_eq!(h.cx.read(|cx| graph.read(cx).mode()), GraphMode::Tasks);
        assert_eq!(state(&mut h).0, "", "{selector}");
        h.keys("n");
    }
}

#[gpui_kit::test]
fn the_graph_shortcuts_work_while_the_graph_has_focus(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        let path = VaultPath::new("projetos/Obra.md").unwrap();
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(h.cx);
    // Logo ao abrir, sem clique nenhum.
    let graph = h.graph();
    let local = |h: &mut Harness| h.cx.read(|cx| graph.read(cx).local());
    h.keys("l");
    assert!(local(&mut h));
    h.keys("l");
    assert!(!local(&mut h));

    // Um clique num botão ou numa parte vazia da barra ou do rodapé.
    h.click("graph-ghosts");
    h.keys("l");
    assert!(local(&mut h), "depois de um botão");
    let area = h.bounds("graph-area");
    for at in [
        point(area.right() - px(8.), area.top() - px(8.)),
        point(area.right() - px(8.), area.bottom() + px(8.)),
    ] {
        h.click("graph-field-search");
        h.cx.simulate_click(at, Modifiers::none());
        settle(h.cx);
        let was = local(&mut h);
        h.keys("l");
        assert_ne!(local(&mut h), was, "depois de um clique em {at:?}");
    }

    // Saindo de um campo com Tab, o Escape também volta ao grafo.
    h.click("graph-field-folder");
    h.keys("tab escape");
    let was = local(&mut h);
    h.keys("l");
    assert_ne!(local(&mut h), was, "depois de Tab e Escape");

    // De volta de outra aba.
    h.view(TASKS_VIEW);
    h.view(GRAPH_VIEW);
    h.keys("t");
    assert_eq!(h.cx.read(|cx| graph.read(cx).mode()), GraphMode::Tasks);
    h.keys("n");
    assert_eq!(h.cx.read(|cx| graph.read(cx).mode()), GraphMode::Notes);
}

fn graph_file(h: &Harness, name: &str) -> String {
    std::fs::read_to_string(h.vault.path().join(".scriba/graph").join(name)).unwrap_or_default()
}

#[gpui_kit::test]
fn a_layout_cut_short_is_not_written_to_disk(cx: &mut TestAppContext) {
    let h = open(cx, LINKED);
    let shell = h.shell.clone();
    // Um quadro desenhado, sem deixar o layout rodar.
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_view(GRAPH_VIEW, window, cx));
    });
    h.cx.update(|window, cx| window.draw(cx).clear(cx));
    let graph = h.graph.borrow().clone().unwrap();
    h.cx.update(|_, cx| graph.update(cx, |graph, cx| graph.set_mode(GraphMode::Tasks, cx)));
    settle(h.cx);
    let saved = graph_file(&h, "notes.json");
    assert!(!saved.contains("Solta.md"), "{saved}");
}

#[gpui_kit::test]
fn a_new_id_does_not_move_or_unpin_the_target(cx: &mut TestAppContext) {
    let mut h = open(cx, &[("a.md", "- [ ] pintar\n"), ("b.md", "- [ ] lixar\n")]);
    let graph = h.graph();
    h.click("graph-tasks");
    let area = h.bounds("graph-area");
    let aside = point(area.left() + px(90.), area.top() + px(90.));
    let from = h.node("lixar");
    h.drag(from, aside);
    let at = h.node("lixar");
    h.menu(at, 1);
    let target = |h: &mut Harness| {
        h.cx.read(|cx| {
            let graph = graph.read(cx);
            let nodes = &graph.data().nodes;
            let at = nodes.iter().position(|node| node.label == "lixar").unwrap();
            (graph.is_pinned(at), graph.positions()[at])
        })
    };
    let before = target(&mut h);
    assert!(before.0);
    let (from, to) = (h.node("pintar"), h.node("lixar"));
    h.shift_drag(from, to);
    assert!(h.read("b.md").contains("[id:: "));
    assert_eq!(target(&mut h), before);
}

#[gpui_kit::test]
fn changing_tabs_does_not_rebuild_the_graph(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    let builds = h.cx.read(|cx| graph.read(cx).builds());
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        let path = VaultPath::new("Casa.md").unwrap();
        shell.update(cx, |shell, cx| shell.open_note(&path, true, window, cx));
    });
    settle(h.cx);
    h.view(GRAPH_VIEW);
    assert_eq!(h.cx.read(|cx| graph.read(cx).builds()), builds);
}

#[gpui_kit::test]
fn positions_of_notes_that_are_gone_are_dropped(cx: &mut TestAppContext) {
    let stale =
        r#"{"version":2,"nodes":{"Sumiu.md":{"x":1.0,"y":2.0},"?velho":{"x":3.0,"y":4.0}}}"#;
    let mut h = open(cx, LINKED);
    write_notes(h.vault.path(), &[(".scriba/graph/notes.json", stale)]);
    h.graph();
    let saved = graph_file(&h, "notes.json");
    assert!(saved.contains("Solta.md"), "{saved}");
    assert!(
        !saved.contains("Sumiu") && !saved.contains("velho"),
        "{saved}"
    );
}

#[gpui_kit::test]
fn a_right_click_on_a_free_node_moves_nothing(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    let before = h.cx.read(|cx| graph.read(cx).positions().to_vec());
    let at = h.node("Solta");
    h.cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    h.cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    settle(h.cx);
    assert_eq!(h.cx.read(|cx| graph.read(cx).positions().to_vec()), before);
}

#[gpui_kit::test]
fn clicking_a_missing_note_creates_and_opens_it(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    h.graph();
    let at = h.node("Sumida");
    h.cx.simulate_click(at, Modifiers::none());
    settle(h.cx);
    assert!(h.vault.path().join("Sumida.md").is_file());
    let shell = h.shell.clone();
    let open = h.cx.read(|cx| shell.read(cx).active_path());
    assert_eq!(open.unwrap().as_str(), "Sumida.md");
}

#[gpui_kit::test]
fn the_tags_and_properties_toggles_change_what_connects_the_notes(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            (
                "dia.md",
                "---\ntags: [Relatorio]\nProjetos: [Connectsys]\n---\n",
            ),
            ("Connectsys.md", ""),
        ],
    );
    let content = h.read("dia.md");
    let edges = |h: &mut Harness| {
        let graph = h.graph();
        graph.read_with(h.cx, |view, _| view.data().edges.len())
    };
    h.graph();
    // Propriedades ligadas e tags desligadas por padrão.
    assert_eq!((h.nodes().len(), edges(&mut h)), (2, 1));
    h.click("graph-tags");
    assert_eq!((h.nodes().len(), edges(&mut h)), (3, 2));
    h.click("graph-properties");
    assert_eq!((h.nodes().len(), edges(&mut h)), (3, 1));

    // "Cor por" agrupa e mostra a legenda; "nenhuma" tira.
    assert!(h.cx.debug_bounds("graph-legend").is_none());
    h.click("graph-color-tag");
    let graph = h.graph();
    assert_eq!(
        graph.read_with(h.cx, |view, _| view.data().groups.clone()),
        ["Relatorio"]
    );
    assert!(h.cx.debug_bounds("graph-legend").is_some());
    h.click("graph-color-none");
    assert!(h.cx.debug_bounds("graph-legend").is_none());

    // O clique numa tag filtra por ela.
    h.graph();
    let tag = h.node("#Relatorio");
    h.cx.simulate_click(tag, Modifiers::none());
    settle(h.cx);
    let graph = h.graph();
    let fields = graph.read_with(h.cx, |view, _| view.filter_fields());
    assert_eq!(
        fields[1].read_with(h.cx, |input, _| input.value().to_string()),
        "Relatorio"
    );
    assert_eq!(h.nodes().len(), 2);
    assert_eq!(h.read("dia.md"), content);
}

#[gpui_kit::test]
fn dragging_one_task_onto_another_writes_the_dependency(cx: &mut TestAppContext) {
    let mut h = open(
        cx,
        &[
            (
                "a.md",
                "# A\r\n\r\n- [ ] pintar\r\n  - [ ] comprar tinta\r\n",
            ),
            ("b.md", "- [ ] lixar\n\ntexto que fica\n"),
        ],
    );
    let graph = h.graph();
    h.click("graph-tasks");
    assert_eq!(h.cx.read(|cx| graph.read(cx).mode()), GraphMode::Tasks);
    assert_eq!(h.nodes(), ["comprar tinta", "lixar", "pintar"]);
    assert_eq!(h.cx.read(|cx| graph.read(cx).data().edges.len()), 1);

    // Arrastar sem Shift só move o nó.
    let (from, to) = (h.node("pintar"), h.node("lixar"));
    h.drag(from, to);
    assert_eq!(h.read("b.md"), "- [ ] lixar\n\ntexto que fica\n");
    assert_eq!(h.cx.read(|cx| graph.read(cx).data().edges.len()), 1);
    let area = h.bounds("graph-area");
    let from = h.node("pintar");
    h.drag(from, point(area.left() + px(90.), area.top() + px(90.)));

    // "pintar" depende de "lixar": o id vai para uma nota, o dependsOn para a outra.
    let (from, to) = (h.node("pintar"), h.node("lixar"));
    h.shift_drag(from, to);
    let (a, b) = (h.read("a.md"), h.read("b.md"));
    let id = b
        .split("[id:: ")
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .expect("id");
    assert_eq!(
        a,
        format!("# A\r\n\r\n- [ ] pintar [dependsOn:: {id}]\r\n  - [ ] comprar tinta\r\n")
    );
    assert_eq!(b, format!("- [ ] lixar [id:: {id}]\n\ntexto que fica\n"));
    assert_eq!(h.cx.read(|cx| graph.read(cx).data().edges.len()), 2);
    // O aviso diz o que foi feito e deixa desfazer.
    let notice = h.cx.read(|cx| graph.read(cx).notice().cloned());
    assert!(notice.is_some_and(|text| text.contains("pintar") && text.contains("lixar")));
    assert!(h.cx.debug_bounds("graph-undo").is_some());

    // O caminho de volta fecharia um ciclo: aparece antes de soltar.
    let (from, to) = (h.node("lixar"), h.node("pintar"));
    let (button, shift) = (MouseButton::Left, Modifiers::shift());
    h.cx.simulate_mouse_down(from, button, shift);
    settle(h.cx);
    h.cx.simulate_mouse_move(to, button, shift);
    settle(h.cx);
    let preview = h.cx.read(|cx| graph.read(cx).link_preview());
    assert_eq!(preview, Some(LinkPreview::Cycle));
    h.cx.simulate_mouse_up(to, button, shift);
    settle(h.cx);
    assert!(h.cx.read(|cx| graph.read(cx).notice().is_some()));
    assert!(h.cx.debug_bounds("graph-undo").is_none());
    assert_eq!((h.read("a.md"), h.read("b.md")), (a.clone(), b.clone()));

    // O menu da aresta remove a dependência; o id fica na outra nota.
    let (from, to) = (h.node("pintar"), h.node("lixar"));
    let middle = point((from.x + to.x) / 2., (from.y + to.y) / 2.);
    h.menu(middle, 1);
    let plain = "# A\r\n\r\n- [ ] pintar\r\n  - [ ] comprar tinta\r\n";
    assert_eq!(
        (h.read("a.md"), h.read("b.md")),
        (plain.to_owned(), b.clone())
    );
    assert_eq!(h.cx.read(|cx| graph.read(cx).data().edges.len()), 1);

    // Desfazer, no rodapé, tira o que acabou de ser criado.
    let (from, to) = (h.node("pintar"), h.node("lixar"));
    h.shift_drag(from, to);
    assert_eq!(h.read("a.md"), a);
    h.click("graph-undo");
    assert_eq!(
        (h.read("a.md"), h.read("b.md")),
        (plain.to_owned(), b.clone())
    );
    assert!(h.cx.read(|cx| graph.read(cx).notice().is_none()));

    // O menu do nó também remove; o "Desfazer" some sozinho depois de um tempo.
    let (from, to) = (h.node("pintar"), h.node("lixar"));
    h.shift_drag(from, to);
    h.cx.executor().advance_clock(Duration::from_secs(10));
    settle(h.cx);
    assert!(h.cx.read(|cx| graph.read(cx).notice().is_none()));
    let at = h.node("lixar");
    h.menu(at, 2);
    assert_eq!(
        (h.read("a.md"), h.read("b.md")),
        (plain.to_owned(), b.clone())
    );

    // Clicar abre a nota da tarefa na linha dela.
    let at = h.node("lixar");
    h.cx.simulate_click(at, Modifiers::none());
    settle(h.cx);
    let shell = h.shell.clone();
    let open = h.cx.read(|cx| shell.read(cx).active_path());
    assert_eq!(open.unwrap().as_str(), "b.md");
}

#[gpui_kit::test]
fn moving_the_camera_redraws_only_at_the_edge_or_when_it_stops(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    let images = |h: &mut Harness| h.cx.read(|cx| graph.read(cx).images());
    let stop = |h: &mut Harness| {
        h.cx.executor().advance_clock(Duration::from_millis(150));
        settle(h.cx);
    };
    stop(&mut h);
    let first = images(&mut h);
    assert!(first > 0);

    // Um passo de lado ainda está dentro da margem do desenho.
    h.keys("left");
    assert_eq!(images(&mut h), first);
    stop(&mut h);
    assert_eq!(images(&mut h), first + 1);

    // Aproximar só amplia a imagem até a câmera parar.
    h.keys("+");
    h.keys("+");
    assert_eq!(images(&mut h), first + 1);
    stop(&mut h);
    assert_eq!(images(&mut h), first + 2);

    // Passar da margem não espera.
    let width = f32::from(h.bounds("graph-area").size.width);
    for _ in 0..=(width * 0.15 / 80.) as usize {
        h.keys("left");
    }
    assert!(images(&mut h) > first + 2);
}

#[gpui_kit::test]
fn a_filter_that_hides_everything_offers_to_clear_it(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    h.graph();
    let all = h.nodes();
    assert!(h.cx.debug_bounds("graph-clear-filters").is_none());
    h.click("graph-field-search");
    h.type_text("nada disso");
    assert!(h.nodes().is_empty());
    h.click("graph-clear-filters");
    assert_eq!(h.nodes(), all);
}

#[gpui_kit::test]
fn a_drag_released_outside_the_graph_lets_go_of_the_node(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    let area = h.bounds("graph-area");
    let corner = point(area.left() + px(40.), area.top() + px(40.));
    let from = h.node("Casa");
    let (button, none) = (MouseButton::Left, Modifiers::none());
    h.cx.simulate_mouse_down(from, button, none);
    h.cx.simulate_mouse_move(corner, button, none);
    settle(h.cx);
    // O botão foi solto fora: o próximo movimento chega sem ele.
    h.cx.simulate_mouse_move(corner, None::<MouseButton>, none);
    settle(h.cx);
    let casa = |h: &mut Harness| {
        h.cx.read(|cx| {
            let graph = graph.read(cx);
            let nodes = &graph.data().nodes;
            let at = nodes.iter().position(|node| node.label == "Casa").unwrap();
            graph.positions()[at]
        })
    };
    let dropped = casa(&mut h);
    assert!(
        !h.cx
            .read(|cx| (0..4).any(|node| graph.read(cx).is_pinned(node)))
    );
    // Outro nó reaquece o layout: um nó que não está preso volta a se mover.
    let other = h.node("Solta");
    h.menu(other, 1);
    assert_ne!(casa(&mut h), dropped);
}

#[gpui_kit::test]
fn rearranging_moves_the_free_nodes_and_keeps_the_pinned_ones(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    let graph = h.graph();
    let area = h.bounds("graph-area");
    let spot = |h: &mut Harness, label: &str| {
        h.cx.read(|cx| {
            let graph = graph.read(cx);
            let nodes = &graph.data().nodes;
            let at = nodes.iter().position(|node| node.label == label).unwrap();
            graph.positions()[at]
        })
    };
    let from = h.node("Solta");
    h.drag(from, point(area.left() + px(40.), area.top() + px(40.)));
    let casa = h.node("Casa");
    h.menu(casa, 1);
    let (free, pinned) = (spot(&mut h, "Solta"), spot(&mut h, "Casa"));
    h.click("graph-reorganize");
    assert_ne!(spot(&mut h, "Solta"), free);
    assert_eq!(spot(&mut h, "Casa"), pinned);
}

#[gpui_kit::test]
fn releasing_a_node_over_the_toolbar_also_lets_go(cx: &mut TestAppContext) {
    let mut h = open(cx, LINKED);
    h.graph();
    let from = h.node("Casa");
    let over = h.bounds("graph-fit").center();
    h.drag(from, over);
    let saved = h.read(".scriba/graph/notes.json");
    assert!(saved.contains("Casa.md") && !saved.contains("pinned"));
}
