//! A pergunta de um plugin antes de sair: voltar não muda nada, e responder
//! segue de onde parou.

use gpui_kit::{Global, Modifiers};
use scriba_shell::plugins::{Other, Plugin, Question, Registrar, turn_off};
use scriba_shell::views::runtime::{Service, register_service};

use super::lifecycle::plugin;
use super::*;

/// Quantas coisas se perderiam ao sair, e o que foi chamado desde que o teste
/// começou.
#[derive(Default)]
struct Busy {
    unsaved: usize,
    calls: Vec<&'static str>,
}

impl Global for Busy {}

fn call(cx: &mut App, what: &'static str) {
    cx.global_mut::<Busy>().calls.push(what);
}

const BUSY: Service = Service {
    ask_exit: |cx| {
        (cx.global::<Busy>().unsaved > 0).then(|| Question {
            title: "Parar e fechar?".into(),
            text: "x".into(),
            ok: "Parar".into(),
            strong: None,
            // Adiado, como o texto que entra na nota. Guarda uma por vez.
            other: Some(Other {
                label: "Guardar".into(),
                first: |cx| {
                    cx.defer(|cx| {
                        cx.global_mut::<Busy>().unsaved -= 1;
                        call(cx, "keep");
                    })
                },
                main: cx.global::<Busy>().unsaved > 1,
            }),
        })
    },
    exiting: |cx| {
        call(cx, "exit");
        None
    },
    ..Service::IDLE
};

fn busy(cx: &mut Registrar) {
    register_service(cx, BUSY);
}

fn open_busy(cx: &mut TestAppContext) -> (TempDir, Shell, &mut VisualTestContext) {
    const PLUGINS: &[Plugin] = &[plugin("busy", busy)];
    fn init(cx: &mut App, settings: Settings, dir: Option<PathBuf>) {
        app::init(cx, settings, dir, PLUGINS);
    }
    let dir = vault(&[("a.md", "x\n")]);
    let asks = Busy {
        unsaved: 1,
        ..Busy::default()
    };
    cx.update(|cx| cx.set_global(asks));
    let (shell, cx) = testing::open(cx, init, pt_br_settings(), dir.path());
    (dir, shell, cx)
}

/// Clica sem desenhar depois: a janela pode fechar com o clique.
fn press(cx: &mut VisualTestContext, button: &'static str) {
    settle(cx);
    let at = cx.debug_bounds(button).expect(button).center();
    cx.simulate_click(at, Modifiers::default());
    cx.run_until_parked();
}

fn closed(cx: &TestAppContext) -> bool {
    cx.update(|cx| cx.windows().is_empty())
}

fn calls(cx: &TestAppContext) -> Vec<&'static str> {
    cx.update(|cx| cx.global::<Busy>().calls.clone())
}

#[gpui_kit::test]
fn closing_asks_first_and_going_back_changes_nothing(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = open_busy(cx);
    let app = cx.cx.clone();
    assert!(!cx.simulate_close());
    settle(cx);
    assert!(cx.debug_bounds("exit-ask").is_some());
    // Fechar de novo não abre outra pergunta por cima.
    assert!(!cx.simulate_close());
    press(cx, "plugin-ask-cancel");
    settle(cx);
    assert!(!has_dialog(cx));
    assert_eq!((closed(&app), calls(&app)), (false, vec![]));

    assert!(!cx.simulate_close());
    press(cx, "plugin-ask-ok");
    assert_eq!((closed(&app), calls(&app)), (true, vec!["exit"]));
}

#[gpui_kit::test]
fn the_other_answer_does_its_part_before_leaving(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = open_busy(cx);
    let app = cx.cx.clone();
    assert!(!cx.simulate_close());
    press(cx, "plugin-ask-other");
    assert_eq!((closed(&app), calls(&app)), (true, vec!["keep", "exit"]));
}

#[gpui_kit::test]
fn what_is_left_after_the_other_answer_asks_again(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = open_busy(cx);
    let app = cx.cx.clone();
    app.update(|cx| cx.global_mut::<Busy>().unsaved = 2);
    assert!(!cx.simulate_close());
    // Sendo a principal, é também a do Enter.
    settle(cx);
    let left = |cx: &mut VisualTestContext, id| cx.debug_bounds(id).unwrap().left();
    assert!(left(cx, "plugin-ask-ok") < left(cx, "plugin-ask-other"));
    keys(cx, "enter");
    settle(cx);
    assert_eq!((closed(&app), calls(&app)), (false, vec!["keep"]));
    assert!(has_dialog(cx));
    press(cx, "plugin-ask-other");
    assert_eq!(
        (closed(&app), calls(&app)),
        (true, vec!["keep", "keep", "exit"])
    );
}

#[gpui_kit::test]
fn the_quit_command_asks_too(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_busy(cx);
    let app = cx.cx.clone();
    on_shell(&shell, cx, |shell, window, cx| shell.quit(window, cx));
    assert!(cx.debug_bounds("exit-ask").is_some());
    assert!(calls(&app).is_empty());
    press(cx, "plugin-ask-ok");
    assert_eq!(calls(&app), ["exit"]);
}

#[gpui_kit::test]
fn a_plugin_that_is_off_does_not_ask(cx: &mut TestAppContext) {
    let (_dir, _shell, cx) = open_busy(cx);
    cx.update(|_, cx| turn_off(cx, "busy"));
    settle(cx);
    assert!(cx.simulate_close());
}
