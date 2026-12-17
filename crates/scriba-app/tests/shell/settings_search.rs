use super::*;
use gpui_kit::component::setting::{SelectIndex, SettingsState};
use scriba_app::settings::ThemeChoice;
use scriba_app::settings_page::SettingsView;
use scriba_app::theme::ACCENT_PRESETS;

const APPEARANCE: usize = 0;
const EDITOR: usize = 1;
const FILES: usize = 2;
const VAULT: usize = 3;

fn open_settings<'a>(
    cx: &'a mut TestAppContext,
    dir: &TempDir,
) -> (Entity<SettingsState>, &'a mut VisualTestContext) {
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    (settings_state(&shell, cx), cx)
}

pub(super) fn settings_state(shell: &Shell, cx: &mut VisualTestContext) -> Entity<SettingsState> {
    on_shell(shell, cx, |w, window, cx| {
        scriba_app::commands::shell::run(w, "settings.open", window, cx)
    });
    let view = cx.update(|window, cx| shell.update(cx, |w, cx| w.view("settings", window, cx)));
    let view = view.unwrap().downcast::<SettingsView>().ok().unwrap();
    view.read_with(cx, |view, _| view.state().clone())
}

pub(super) fn search(state: &Entity<SettingsState>, cx: &mut VisualTestContext, query: &str) {
    cx.update(|window, cx| state.update(cx, |s, cx| s.set_query(query, window, cx)));
    settle(cx);
}

/// A página continua aberta só se a busca a deixa aparecer.
pub(super) fn shows(
    state: &Entity<SettingsState>,
    cx: &mut VisualTestContext,
    page_ix: usize,
) -> bool {
    let index = SelectIndex {
        page_ix,
        group_ix: None,
    };
    cx.update(|_, cx| state.update(cx, |s, cx| s.set_selected_index(index, cx)));
    settle(cx);
    cx.update(|_, cx| state.read(cx).selected_index().page_ix) == page_ix
}

#[gpui_kit::test]
fn fonts_are_found_by_name_without_accents_and_in_english(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (state, cx) = open_settings(cx, &dir);
    for query in ["fonte", "codigo", "font"] {
        search(&state, cx, query);
        assert!(shows(&state, cx, EDITOR), "{query}");
        assert!(!shows(&state, cx, VAULT), "{query}");
    }
    search(&state, cx, "fonte");
    assert!(shows(&state, cx, APPEARANCE));
}

#[gpui_kit::test]
fn a_search_without_results_hides_the_pages(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (state, cx) = open_settings(cx, &dir);
    search(&state, cx, "zzzxyz");
    assert!(cx.debug_bounds("settings-no-results").is_some());
}

#[gpui_kit::test]
fn english_only_words_find_the_page(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (state, cx) = open_settings(cx, &dir);
    search(&state, cx, "line height");
    assert!(shows(&state, cx, EDITOR));
    assert!(!shows(&state, cx, VAULT));
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
    settle(cx);
}

fn appearance(cx: &mut VisualTestContext) -> (ThemeChoice, Option<String>) {
    cx.update(|_, cx| {
        let a = &app::settings(cx).appearance;
        (a.theme, a.accent.clone())
    })
}

#[gpui_kit::test]
fn theme_cards_set_the_theme(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (_state, cx) = open_settings(cx, &dir);
    click(cx, "settings.theme.dark");
    assert_eq!(appearance(cx).0, ThemeChoice::Dark);
    click(cx, "settings.theme.system");
    assert_eq!(appearance(cx).0, ThemeChoice::System);
}

#[gpui_kit::test]
fn accent_swatches_write_the_preset_and_orange_writes_none(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (_state, cx) = open_settings(cx, &dir);
    click(cx, "accent-1");
    assert_eq!(appearance(cx).1.as_deref(), Some(ACCENT_PRESETS[1]));
    click(cx, "accent-0");
    assert_eq!(appearance(cx).1, None);
}

#[gpui_kit::test]
fn the_vault_page_says_which_vault_the_options_belong_to(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (state, cx) = open_settings(cx, &dir);
    assert!(shows(&state, cx, VAULT));
    assert!(cx.debug_bounds("settings-vault-scope").is_some());
}

#[gpui_kit::test]
fn the_md_files_section_is_found_by_its_title(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (state, cx) = open_settings(cx, &dir);
    search(&state, cx, ".md");
    assert!(shows(&state, cx, FILES));
    assert!(!shows(&state, cx, APPEARANCE));
}
