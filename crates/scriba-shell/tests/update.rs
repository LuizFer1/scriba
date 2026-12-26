//! A atualização na janela: o que aparece, quando verifica e como é desligada.
//! A verificação em si é de mentira; a de verdade é testada em `scriba-core`.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use gpui_kit::component::WindowExt as _;
use gpui_kit::{AppContext as _, Entity, Modifiers, TestAppContext, VisualTestContext};
use scriba_core::update::{Checked, Error, Version};
use scriba_core::vault::VaultPath;
use scriba_shell::app;
use scriba_shell::settings::Settings;
use scriba_shell::update::{self, CHECK_EVERY, Source, Status};
use scriba_shell::workspace::Workspace;

fn settle(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    cx.run_until_parked();
}

/// A janela sobre `folder`, com uma fonte que sempre acha a versão 9.0.0.
fn open<'a>(
    cx: &'a mut TestAppContext,
    settings: Settings,
    folder: &Path,
    state: &Path,
) -> (
    Entity<Workspace>,
    Arc<AtomicUsize>,
    &'a mut VisualTestContext,
) {
    open_with(cx, settings, folder, state, |_| {
        Ok(Checked::Ready(Version::new(9, 0, 0)))
    })
}

/// A janela sobre `folder`; `answer` recebe o número da verificação, a partir de
/// zero.
fn open_with<'a>(
    cx: &'a mut TestAppContext,
    settings: Settings,
    folder: &Path,
    state: &Path,
    answer: impl Fn(usize) -> Result<Checked, Error> + Send + Sync + 'static,
) -> (
    Entity<Workspace>,
    Arc<AtomicUsize>,
    &'a mut VisualTestContext,
) {
    cx.executor().allow_parking();
    let checks = Arc::new(AtomicUsize::new(0));
    let count = checks.clone();
    let source = Source {
        check: Arc::new(move || answer(count.fetch_add(1, Ordering::SeqCst))),
        state_dir: state.to_owned(),
    };
    cx.update(|cx| {
        gpui_kit::init(cx);
        app::init(cx, settings, None, &[]);
        update::init(cx, Some(source));
    });
    let slot: Rc<RefCell<Option<Entity<Workspace>>>> = Rc::default();
    let out = slot.clone();
    let (_, cx) = cx.add_window_view(|window, cx| {
        let workspace = cx.new(|cx| Workspace::new(window, cx));
        *out.borrow_mut() = Some(workspace.clone());
        gpui_kit::base::Root::new(workspace, window, cx)
    });
    let shell = slot.borrow().clone().unwrap();
    let folder = folder.to_owned();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&folder, window, cx));
    });
    settle(cx);
    (shell, checks, cx)
}

#[gpui_kit::test]
fn a_downloaded_version_is_announced_and_checked_every_six_hours(cx: &mut TestAppContext) {
    let vault = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let (_, checks, cx) = open(cx, Settings::default(), vault.path(), state.path());

    assert_eq!(checks.load(Ordering::SeqCst), 1);
    assert!(cx.debug_bounds("rail-settings-update").is_some());
    assert!(cx.debug_bounds("update-notice").is_some());
    assert_eq!(
        cx.update(|_, cx| update::status(cx)),
        Status::Ready(Version::new(9, 0, 0))
    );

    cx.executor().advance_clock(CHECK_EVERY);
    settle(cx);
    assert_eq!(checks.load(Ordering::SeqCst), 2);
}

#[gpui_kit::test]
fn the_settings_menu_marks_the_download_and_the_page_offers_the_restart(cx: &mut TestAppContext) {
    let vault = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let (shell, _, cx) = open(cx, Settings::default(), vault.path(), state.path());
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            scriba_shell::commands::shell::run(shell, "settings.open", window, cx)
        })
    });
    settle(cx);
    assert!(cx.debug_bounds("settings-update-dot").is_some());
    assert!(cx.debug_bounds("update-restart").is_none());

    // Sem plugins não há a página Diárias, e Atualizações é a quinta.
    let updates = cx.debug_bounds("settings-menu-4").unwrap().center();
    cx.simulate_click(updates, Modifiers::default());
    settle(cx);
    assert!(cx.debug_bounds("update-restart").is_some());
    assert!(cx.update(|_, cx| update::last_check(cx)).is_some());
}

#[gpui_kit::test]
fn turning_updates_off_stops_checking_and_drops_the_download(cx: &mut TestAppContext) {
    let vault = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let staged = state.path().join("staged");
    std::fs::create_dir_all(&staged).unwrap();
    std::fs::write(staged.join("scriba-9.0.0-linux-x64.tar.gz"), b"x").unwrap();
    let (_, checks, cx) = open(cx, Settings::default(), vault.path(), state.path());

    assert!(cx.debug_bounds("update-notice").is_some());
    cx.update(|_, cx| app::update_settings(cx, |s| s.auto_update = false));
    // O aviso sai junto com a versão.
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);

    assert!(cx.debug_bounds("rail-settings-update").is_none());
    assert!(cx.debug_bounds("update-notice").is_none());
    assert_eq!(cx.update(|_, cx| update::status(cx)), Status::Idle);
    assert!(!staged.exists());

    cx.executor().advance_clock(CHECK_EVERY * 2);
    settle(cx);
    assert_eq!(checks.load(Ordering::SeqCst), 1);
}

#[gpui_kit::test]
fn with_updates_off_only_check_now_looks(cx: &mut TestAppContext) {
    let vault = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let settings = Settings {
        auto_update: false,
        ..Settings::default()
    };
    let (shell, checks, cx) = open(cx, settings, vault.path(), state.path());
    cx.executor().advance_clock(CHECK_EVERY * 2);
    settle(cx);
    assert_eq!(checks.load(Ordering::SeqCst), 0);

    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.check_for_updates(window, cx));
    });
    settle(cx);

    assert_eq!(checks.load(Ordering::SeqCst), 1);
    assert!(cx.debug_bounds("rail-settings-update").is_some());
}

#[gpui_kit::test]
fn restarting_to_update_asks_about_unsaved_text_first(cx: &mut TestAppContext) {
    let vault = tempfile::tempdir().unwrap();
    std::fs::write(vault.path().join("a.md"), "um\n").unwrap();
    let state = tempfile::tempdir().unwrap();
    let settings = Settings {
        autosave: false,
        ..Settings::default()
    };
    let (shell, _, cx) = open(cx, settings, vault.path(), state.path());
    let path = VaultPath::new("a.md").unwrap();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_note(&path, false, window, cx));
    });
    settle(cx);
    cx.simulate_input("dois ");
    settle(cx);

    // O aviso termina de entrar antes do clique.
    cx.executor().advance_clock(Duration::from_secs(1));
    settle(cx);
    let button = cx.debug_bounds("update-notice-restart").unwrap().center();
    cx.simulate_click(button, Modifiers::default());
    settle(cx);

    assert!(cx.update(|window, cx| window.has_active_dialog(cx)));
    assert_eq!(
        std::fs::read_to_string(vault.path().join("a.md")).unwrap(),
        "um\n"
    );
}

const MINUTE: Duration = Duration::from_secs(60);

#[gpui_kit::test]
fn a_rate_limit_is_announced_calmly_and_tried_again_when_it_ends(cx: &mut TestAppContext) {
    let vault = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let until = SystemTime::now() + 20 * MINUTE;
    let (shell, checks, cx) = open_with(
        cx,
        Settings::default(),
        vault.path(),
        state.path(),
        move |nth| match nth {
            0 => Err(Error::Busy {
                until,
                limited: true,
            }),
            _ => Ok(Checked::UpToDate),
        },
    );

    let status = cx.update(|_, cx| update::status(cx));
    assert_eq!(
        status,
        Status::Waiting {
            until,
            limited: true,
            retries: true,
        }
    );
    let message = update::describe(&status);
    assert!(message.contains(&update::clock(until)), "{message}");
    assert!(!message.contains("{time}"));
    // Nada de ponto de atualização na engrenagem.
    assert!(cx.debug_bounds("rail-settings-update").is_none());

    cx.executor().advance_clock(19 * MINUTE);
    settle(cx);
    assert_eq!(checks.load(Ordering::SeqCst), 1);
    cx.executor().advance_clock(2 * MINUTE);
    settle(cx);
    assert_eq!(checks.load(Ordering::SeqCst), 2);
    assert_eq!(cx.update(|_, cx| update::status(cx)), Status::UpToDate);

    // Depois, o intervalo normal volta.
    cx.executor().advance_clock(CHECK_EVERY - 5 * MINUTE);
    settle(cx);
    assert_eq!(checks.load(Ordering::SeqCst), 2);
    cx.executor().advance_clock(10 * MINUTE);
    settle(cx);
    assert_eq!(checks.load(Ordering::SeqCst), 3);
    drop(shell);
}

#[gpui_kit::test]
fn check_now_during_a_wait_answers_with_the_same_message(cx: &mut TestAppContext) {
    let vault = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let until = SystemTime::now() + 20 * MINUTE;
    let settings = Settings {
        auto_update: false,
        ..Settings::default()
    };
    let (shell, checks, cx) = open_with(cx, settings, vault.path(), state.path(), move |_| {
        Err(Error::Busy {
            until,
            limited: false,
        })
    });
    for _ in 0..2 {
        cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.check_for_updates(window, cx));
        });
        settle(cx);
    }
    // Quem segura a rede é a verificação (testada no core); aqui, a resposta é a
    // mesma e, com as automáticas desligadas, nada fica marcado.
    assert_eq!(
        cx.update(|_, cx| update::status(cx)),
        Status::Waiting {
            until,
            limited: false,
            retries: false,
        }
    );
    cx.executor().advance_clock(CHECK_EVERY * 2);
    settle(cx);
    assert_eq!(checks.load(Ordering::SeqCst), 2);
}

#[gpui_kit::test]
fn a_failed_check_does_not_hide_the_version_already_downloaded(cx: &mut TestAppContext) {
    let vault = tempfile::tempdir().unwrap();
    let state = tempfile::tempdir().unwrap();
    let until = SystemTime::now() + 20 * MINUTE;
    let (_, checks, cx) = open_with(
        cx,
        Settings::default(),
        vault.path(),
        state.path(),
        move |nth| match nth {
            0 => Ok(Checked::Ready(Version::new(9, 0, 0))),
            1 => Err(Error::Busy {
                until,
                limited: true,
            }),
            _ => Ok(Checked::Ready(Version::new(9, 0, 0))),
        },
    );
    cx.executor().advance_clock(CHECK_EVERY);
    settle(cx);
    assert_eq!(checks.load(Ordering::SeqCst), 2);
    assert_eq!(
        cx.update(|_, cx| update::status(cx)),
        Status::Ready(Version::new(9, 0, 0))
    );
    assert!(cx.debug_bounds("rail-settings-update").is_some());
    // E a nova tentativa continua marcada pelo prazo do servidor.
    cx.executor().advance_clock(21 * MINUTE);
    settle(cx);
    assert_eq!(checks.load(Ordering::SeqCst), 3);
}
