//! O que vive no aplicativo inteiro segue o plugin que o trouxe: serviços,
//! relógio, bandeja, indicadores e o resto dos registros.

use gpui_kit::assets::IconName;
use gpui_kit::{
    AnyElement, AnyView, AppContext as _, Context, Global, InteractiveElement as _,
    IntoElement as _, ParentElement as _, Render, Styled as _, Window, div, px,
};
use scriba_core::preview::InlineField;
use scriba_shell::editor::{Chip, ChipContext, InlineFields, register_inline_fields};
use scriba_shell::i18n::Locales;
use scriba_shell::plugins::{Plugin, Profile, Registrar, turn_off, turn_on};
use scriba_shell::settings_page::model::{Page, Row};
use scriba_shell::settings_page::registry::{
    Group, SettingsPage, register_settings_page, register_vault_row,
};
use scriba_shell::single_instance::{Action, External};
use scriba_shell::views::host::{self, StatusItem, TrayEntry};
use scriba_shell::views::runtime::{self, Service};
use scriba_shell::views::tray_model;
use scriba_shell::workspace::external::register_task_request;
use scriba_shell::workspace::overlay::register_overlay;

use super::*;

/// As chamadas que os de mentira receberam, na ordem.
#[derive(Default)]
struct Calls(Vec<&'static str>);

impl Global for Calls {}

fn call(cx: &mut App, what: &'static str) {
    cx.default_global::<Calls>().0.push(what);
}

/// O que aconteceu desde a última leitura.
fn calls(cx: &mut VisualTestContext) -> Vec<&'static str> {
    cx.update(|_, cx| std::mem::take(&mut cx.default_global::<Calls>().0))
}

/// Sempre correndo: segura o relógio enquanto está ligado.
const COUNTING: Service = Service {
    start: |cx| call(cx, "start"),
    vault_changed: |root, cx| {
        call(
            cx,
            if root.is_some() {
                "vault some"
            } else {
                "vault none"
            },
        )
    },
    tick: |_, _, cx| call(cx, "tick"),
    running: |_| true,
    quit: |cx| call(cx, "quit"),
    off: |cx| call(cx, "off"),
    ..Service::IDLE
};

/// Nunca corre: só vê se o relógio bate.
const WATCHING: Service = Service {
    tick: |_, _, cx| call(cx, "watch"),
    ..Service::IDLE
};

fn tray_entry(id: &'static str, order: u8) -> TrayEntry {
    TrayEntry {
        id,
        order,
        label: |_| Some(("x".into(), true)),
        run: |_| {},
        tooltip: |_| None,
    }
}

fn marker(id: &'static str) -> Option<AnyElement> {
    let marker = div().debug_selector(move || id.to_owned()).w(px(10.));
    Some(marker.child("x").into_any_element())
}

/// Fica ligado, com um item de cada lado do de `probe`.
fn still(cx: &mut Registrar) {
    runtime::register_service(cx, WATCHING);
    host::register_tray_entry(cx, tray_entry("first", 10));
    host::register_tray_entry(cx, tray_entry("last", 30));
    host::register_status_item(
        cx,
        StatusItem {
            id: "first",
            order: 1,
            render: |_, _| marker("status-first"),
        },
    );
    host::register_status_item(
        cx,
        StatusItem {
            id: "last",
            order: 3,
            render: |_, _| marker("status-last"),
        },
    );
}

fn long_chip(field: &InlineField, _: &ChipContext) -> Chip {
    Chip {
        text: format!(
            "uma\u{a0}etiqueta\u{a0}bem\u{a0}comprida\u{a0}{}",
            field.value
        ),
        alert: false,
    }
}

fn probe(cx: &mut Registrar) {
    runtime::register_service(cx, COUNTING);
    host::register_tray_entry(cx, tray_entry("probe", 20));
    host::register_status_item(
        cx,
        StatusItem {
            id: "probe",
            order: 2,
            render: |_, _| marker("status-probe"),
        },
    );
    host::register_view_status(cx, "probe", |_, _| marker("view-status-probe"));
    register_overlay(cx, |_| marker("overlay-probe"));
    register_inline_fields(
        cx,
        InlineFields {
            names: &["due"],
            chip: long_chip,
        },
    );
    register_task_request(cx, |_, _, _, cx| call(cx, "task"));
    register_settings_page(
        cx,
        SettingsPage {
            group: Group::App,
            order: 20,
            build: |_, _| Page::new("view.graph", IconName::File, Vec::new()),
            takes_vault_sections: false,
        },
    );
    register_vault_row(cx, |_| {
        Row::option("view.graph", None, |_, _| {
            marker("vault-row-probe").unwrap_or_else(|| div().into_any_element())
        })
    });
}

pub(super) const fn plugin(id: &'static str, register: fn(&mut Registrar)) -> Plugin {
    Plugin {
        id,
        profile: Profile::Full,
        locales: Locales {
            pt_br: "{}",
            en: "{}",
        },
        register,
        about: None,
        needs: &[],
        ask: None,
        arrives_off: false,
    }
}

fn init_probes(cx: &mut App, settings: Settings, dir: Option<PathBuf>) {
    let plugins = [plugin("still", still), plugin("probe", probe)];
    app::init(cx, settings, dir, &plugins);
}

fn open_probes<'a>(
    cx: &'a mut TestAppContext,
    settings: Settings,
    folder: &Path,
) -> (Shell, &'a mut VisualTestContext) {
    testing::open(cx, init_probes, settings, folder)
}

fn turn(cx: &mut VisualTestContext, on: bool) {
    cx.update(|_, cx| {
        if on {
            turn_on(cx, "probe");
        } else {
            turn_off(cx, "probe");
        }
    });
    settle(cx);
}

/// Um segundo de cada vez, para o relógio se rearmar entre eles.
fn seconds(cx: &mut VisualTestContext, count: u32) {
    for _ in 0..count {
        wait(cx, 1);
    }
}

fn without_ticks(calls: Vec<&'static str>) -> Vec<&'static str> {
    calls
        .into_iter()
        .filter(|call| !matches!(*call, "tick" | "watch"))
        .collect()
}

#[gpui_kit::test]
fn a_service_is_closed_and_opened_with_its_plugin(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    // Iniciar com o sistema mexe nas preferências antes de a janela ficar pronta.
    let settings = Settings {
        start_with_system: true,
        ..Settings::default()
    };
    let (_shell, cx) = open_probes(cx, settings, dir.path());
    assert_eq!(without_ticks(calls(cx)), ["start", "vault some"]);

    turn(cx, false);
    assert_eq!(without_ticks(calls(cx)), ["off", "vault none", "quit"]);
    seconds(cx, 2);
    assert!(!calls(cx).contains(&"tick"));

    turn(cx, true);
    assert_eq!(without_ticks(calls(cx)), ["start", "vault some"]);
    seconds(cx, 1);
    assert!(calls(cx).contains(&"tick"));
}

#[gpui_kit::test]
fn a_plugin_off_from_the_start_is_opened_only_when_turned_on(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let mut settings = Settings::default();
    settings.plugins.insert("probe".to_owned(), false);
    let (_shell, cx) = open_probes(cx, settings, dir.path());
    seconds(cx, 2);
    // Só o que ficou ligado bateu, na vez em que a janela se ligou.
    assert_eq!(calls(cx), ["watch"]);

    turn(cx, true);
    assert_eq!(without_ticks(calls(cx)), ["start", "vault some"]);
}

#[gpui_kit::test]
fn the_clock_stops_when_the_only_one_running_leaves(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open_probes(cx, Settings::default(), dir.path());
    calls(cx);
    seconds(cx, 2);
    assert!(calls(cx).contains(&"watch"));

    turn(cx, false);
    // A batida já marcada ainda vem; dela em diante, nenhuma.
    seconds(cx, 1);
    calls(cx);
    seconds(cx, 3);
    assert!(calls(cx).is_empty());

    turn(cx, true);
    calls(cx);
    seconds(cx, 1);
    assert!(calls(cx).contains(&"watch"));
}

fn tray_ids(cx: &mut VisualTestContext) -> Vec<&'static str> {
    cx.update(|_, cx| tray_model(cx).items.iter().map(|item| item.id).collect())
}

/// Os indicadores dos de mentira, da esquerda para a direita.
fn indicators(cx: &mut VisualTestContext) -> Vec<&'static str> {
    let mut drawn: Vec<_> = ["status-first", "status-probe", "status-last"]
        .into_iter()
        .filter_map(|id| Some((cx.debug_bounds(id)?.left(), id)))
        .collect();
    drawn.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    drawn.into_iter().map(|(_, id)| id).collect()
}

#[gpui_kit::test]
fn tray_items_and_indicators_return_to_the_same_place(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open_probes(cx, Settings::default(), dir.path());
    let tray = ["app.open", "first", "probe", "last", "app.quit"];
    let status = ["status-first", "status-probe", "status-last"];
    assert_eq!(tray_ids(cx), tray);
    assert_eq!(indicators(cx), status);

    turn(cx, false);
    assert_eq!(tray_ids(cx), ["app.open", "first", "last", "app.quit"]);
    assert_eq!(indicators(cx), ["status-first", "status-last"]);

    turn(cx, true);
    assert_eq!(tray_ids(cx), tray);
    assert_eq!(indicators(cx), status);
}

struct Empty;

impl Render for Empty {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl gpui_kit::IntoElement {
        div()
    }
}

fn view_status_shown(cx: &mut VisualTestContext) -> bool {
    cx.update(|_, cx| {
        let view = AnyView::from(cx.new(|_| Empty));
        host::render_view_status("probe", &view, cx).is_some()
    })
}

/// A distância entre o começo do campo e o que vem depois dele: a etiqueta é
/// bem mais larga que o texto escrito.
fn field_width(shell: &Shell, cx: &mut VisualTestContext) -> f32 {
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.read_with(cx, |editor, _| {
        let left = |needle| {
            let at = editor.text().find(needle).unwrap();
            f32::from(editor.bounds_for_offset(at).unwrap().origin.x)
        };
        left(" fim") - left("[due")
    })
}

fn ask_for_task(shell: &Shell, cx: &mut VisualTestContext, folder: &Path) {
    let external = External {
        vault: folder.to_owned(),
        action: Action::Task {
            text: "x".to_owned(),
            note: None,
            due: None,
        },
        from_link: false,
    };
    on_shell(shell, cx, |shell, window, cx| {
        shell.run_external(external, window, cx)
    });
}

fn click(cx: &mut VisualTestContext, id: &'static str) {
    let bounds = cx.debug_bounds(id).expect("na tela");
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

#[gpui_kit::test]
fn the_other_registries_skip_a_plugin_that_is_off(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "antes\n\n- [ ] a [due:: 1] fim\n")]);
    let (shell, cx) = open_probes(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let chip = field_width(&shell, cx);
    for on in [true, false, true] {
        turn(cx, on);
        assert_eq!(cx.debug_bounds("overlay-probe").is_some(), on);
        assert_eq!(view_status_shown(cx), on);
        assert_eq!(field_width(&shell, cx) >= chip, on);
        calls(cx);
        ask_for_task(&shell, cx, dir.path());
        assert_eq!(calls(cx).contains(&"task"), on);
    }

    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view("settings", window, cx)
    });
    // A página de `probe` é a oitava, depois das sete da base.
    for on in [true, false] {
        turn(cx, on);
        assert_eq!(cx.debug_bounds("settings-menu-7").is_some(), on);
        click(cx, "settings-menu-2");
        assert_eq!(cx.debug_bounds("vault-row-probe").is_some(), on);
    }
}
