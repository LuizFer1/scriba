use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{Hsla, rgb};
use scriba_shell::theme::watch;

use super::*;

const THEME_FILE: &str = "theme.json";

fn primary(cx: &mut VisualTestContext) -> Hsla {
    cx.update(|_, cx| cx.theme().primary)
}

/// Deixa o vigia (outra thread) e o relógio de mentira andarem até `done` ou 2 s.
fn wait_until(cx: &mut VisualTestContext, done: impl Fn(&mut VisualTestContext) -> bool) -> bool {
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(50));
        cx.executor().advance_clock(Duration::from_millis(200));
        settle(cx);
        if done(cx) {
            return true;
        }
    }
    false
}

fn notices(cx: &mut VisualTestContext) -> usize {
    cx.update(|window, cx| window.notifications(cx).len())
}

fn open_watching<'a>(
    cx: &'a mut TestAppContext,
    config: &TempDir,
) -> (TempDir, &'a mut VisualTestContext) {
    let notes = vault(&[("a.md", "x")]);
    let (_, cx) = open(cx, pt_br_settings(), notes.path());
    cx.update(|_, cx| watch::start(config.path(), cx));
    (notes, cx)
}

#[gpui_kit::test]
fn saving_theme_json_changes_the_colors_and_deleting_it_restores_them(cx: &mut TestAppContext) {
    let config = tempfile::tempdir().unwrap();
    let (_notes, cx) = open_watching(cx, &config);
    let default = primary(cx);
    let path = config.path().join(THEME_FILE);

    let accent = r##"{ "light": { "accent": "#e11d48" }, "dark": { "accent": "#e11d48" } }"##;
    std::fs::write(&path, accent).unwrap();
    assert!(wait_until(cx, |cx| primary(cx) == rgb(0xe11d48).into()));
    assert_eq!(notices(cx), 0);

    std::fs::remove_file(&path).unwrap();
    assert!(wait_until(cx, |cx| primary(cx) == default));
}

const ACCENT: &str = r##"{ "light": { "accent": "#e11d48" }, "dark": { "accent": "#e11d48" } }"##;

#[gpui_kit::test]
fn a_broken_theme_file_keeps_the_colors_and_warns_once(cx: &mut TestAppContext) {
    let config = tempfile::tempdir().unwrap();
    let (_notes, cx) = open_watching(cx, &config);
    let path = config.path().join(THEME_FILE);

    std::fs::write(&path, ACCENT).unwrap();
    assert!(wait_until(cx, |cx| primary(cx) == rgb(0xe11d48).into()));

    std::fs::write(&path, "{ quebrado").unwrap();
    assert!(wait_until(cx, |cx| notices(cx) == 1));
    assert_eq!(primary(cx), rgb(0xe11d48).into());

    std::fs::write(&path, "{ quebrado").unwrap();
    wait_until(cx, |_| false);
    assert_eq!(notices(cx), 1);
}

#[gpui_kit::test]
fn saving_settings_json_does_not_reload_the_theme(cx: &mut TestAppContext) {
    let config = tempfile::tempdir().unwrap();
    std::fs::write(config.path().join(THEME_FILE), ACCENT).unwrap();
    let (_notes, cx) = open_watching(cx, &config);
    let default = primary(cx);

    std::fs::write(config.path().join("settings.json"), "{}").unwrap();
    wait_until(cx, |_| false);
    assert_eq!(primary(cx), default);
}
