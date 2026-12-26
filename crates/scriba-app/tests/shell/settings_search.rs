use super::*;
use gpui_kit::{px, size};
use scriba_app::settings::ThemeChoice;
use scriba_app::settings_page::SettingsView;
use scriba_app::theme::ACCENT_PRESETS;

const APPEARANCE: usize = 0;
const EDITOR: usize = 1;
const FILES: usize = 2;
const VAULT: usize = 3;
const PLUGINS: usize = 5;

fn open_settings<'a>(
    cx: &'a mut TestAppContext,
    dir: &TempDir,
) -> (Entity<SettingsView>, &'a mut VisualTestContext) {
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    (settings_state(&shell, cx), cx)
}

pub(super) fn settings_state(shell: &Shell, cx: &mut VisualTestContext) -> Entity<SettingsView> {
    on_shell(shell, cx, |w, window, cx| {
        scriba_app::commands::shell::run(w, "settings.open", window, cx)
    });
    let view = cx.update(|window, cx| shell.update(cx, |w, cx| w.view("settings", window, cx)));
    view.unwrap().downcast::<SettingsView>().ok().unwrap()
}

pub(super) fn search(view: &Entity<SettingsView>, cx: &mut VisualTestContext, query: &str) {
    cx.update(|window, cx| view.update(cx, |v, cx| v.set_query(query, window, cx)));
    settle(cx);
}

/// A página continua aberta só se a busca a deixa aparecer.
pub(super) fn shows(view: &Entity<SettingsView>, cx: &mut VisualTestContext, page: usize) -> bool {
    cx.update(|_, cx| view.update(cx, |v, cx| v.select(page, cx)));
    settle(cx);
    cx.update(|_, cx| view.read(cx).shown_page(cx)) == Some(page)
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
fn a_ribbon_item_finds_the_page_that_hides_it(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (state, cx) = open_settings(cx, &dir);
    search(&state, cx, "calendario");
    assert!(shows(&state, cx, APPEARANCE));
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
fn the_vault_buttons_fit_the_minimum_window(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (state, cx) = open_settings(cx, &dir);
    assert!(shows(&state, cx, FILES));
    let measure = |cx: &mut VisualTestContext, width: f32| {
        cx.simulate_resize(size(px(width), px(420.)));
        settle(cx);
        ["vault-reveal", "vault-switch"].map(|selector| cx.debug_bounds(selector).expect(selector))
    };
    let wide = measure(cx, 1900.);
    for (wide, narrow) in wide.iter().zip(measure(cx, 640.)) {
        assert_eq!(wide.size, narrow.size);
        assert!(narrow.right() <= px(640.), "{narrow:?}");
    }
}

#[gpui_kit::test]
fn the_md_files_section_is_found_by_its_title(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (state, cx) = open_settings(cx, &dir);
    search(&state, cx, ".md");
    assert!(shows(&state, cx, FILES));
    assert!(!shows(&state, cx, APPEARANCE));
}

/// A página Plugins aberta.
pub(super) fn open_plugins<'a>(
    cx: &'a mut TestAppContext,
    dir: &TempDir,
) -> (Entity<SettingsView>, &'a mut VisualTestContext) {
    let (state, cx) = open_settings(cx, dir);
    assert!(shows(&state, cx, PLUGINS));
    (state, cx)
}

#[gpui_kit::test]
fn the_switch_turns_a_plugin_off_and_on(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (_state, cx) = open_plugins(cx, &dir);
    assert!(cx.debug_bounds("plugins-count-14-14").is_some());
    assert!(cx.debug_bounds("plugin-card-search").is_some());

    click(cx, "plugin-switch-search");
    assert!(cx.debug_bounds("rail-search").is_none());
    assert!(cx.debug_bounds("plugins-count-13-14").is_some());
    assert!(cx.debug_bounds("plugin-off-note").is_none());

    click(cx, "plugin-switch-search");
    assert!(cx.debug_bounds("rail-search").is_some());
    assert!(cx.debug_bounds("plugins-count-14-14").is_some());
    assert!(cx.debug_bounds("plugin-off-note").is_some());

    // O interruptor também escolhe, e a linha só escolhe.
    click(cx, "plugin-switch-tags");
    assert!(cx.debug_bounds("plugin-card-tags").is_some());
    assert!(cx.debug_bounds("plugins-count-13-14").is_some());
    click(cx, "plugin-row-bases");
    assert!(cx.debug_bounds("plugin-card-bases").is_some());
    assert!(cx.debug_bounds("plugins-count-13-14").is_some());
}

#[gpui_kit::test]
fn the_right_column_keeps_a_readable_width(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (_state, cx) = open_plugins(cx, &dir);
    for (width, beside) in [(1900., true), (1500., true), (1200., false)] {
        cx.simulate_resize(size(px(width), px(900.)));
        settle(cx);
        let row = cx.debug_bounds("plugin-row-search").unwrap();
        let aside = cx.debug_bounds("settings-aside").unwrap();
        assert!(aside.size.width >= px(280.), "{width}: {aside:?}");
        assert_eq!(aside.left() >= row.right(), beside, "{width}: {aside:?}");
        assert!(row.right() <= px(width), "{width}: {row:?}");
    }
}

#[gpui_kit::test]
fn the_filter_keeps_what_matches(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (_state, cx) = open_plugins(cx, &dir);
    click(cx, "plugins-filter");
    type_text(cx, "saida");
    assert!(cx.debug_bounds("plugin-row-outgoing").is_some());
    for hidden in ["plugin-row-search", "plugin-row-bases", "plugins-empty"] {
        assert!(cx.debug_bounds(hidden).is_none(), "{hidden}");
    }

    keys(cx, "ctrl-a");
    type_text(cx, "kanban");
    assert!(cx.debug_bounds("plugins-empty").is_some());
    assert!(cx.debug_bounds("plugin-row-outgoing").is_none());
}

#[gpui_kit::test]
fn the_settings_search_finds_a_plugin(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (state, cx) = open_settings(cx, &dir);
    search(&state, cx, "backlinks");
    assert!(shows(&state, cx, PLUGINS));
    assert!(cx.debug_bounds("plugin-row-backlinks").is_some());
    assert!(cx.debug_bounds("plugin-row-search").is_none());

    // Pelo título da página, ela vem inteira.
    search(&state, cx, "plugins");
    assert!(shows(&state, cx, PLUGINS));
    assert!(cx.debug_bounds("plugin-row-search").is_some());
}

#[gpui_kit::test]
fn the_filter_and_the_settings_search_work_together(cx: &mut TestAppContext) {
    let dir = vault(&[]);
    let (state, cx) = open_plugins(cx, &dir);
    // Filtro e depois busca: a página continua no menu e diz por que está vazia.
    click(cx, "plugins-filter");
    type_text(cx, "kanban");
    search(&state, cx, "backlinks");
    assert!(shows(&state, cx, PLUGINS));
    assert!(cx.debug_bounds("plugins-empty").is_some());

    // Busca e depois filtro: digitar não tira a página.
    click(cx, "plugins-filter");
    keys(cx, "ctrl-a");
    type_text(cx, "tags");
    assert!(cx.debug_bounds("plugins-filter").is_some());
    assert!(cx.debug_bounds("plugins-empty").is_some());
    assert!(cx.debug_bounds("plugin-row-tags").is_none());

    keys(cx, "ctrl-a");
    type_text(cx, "back");
    assert!(cx.debug_bounds("plugin-row-backlinks").is_some());
    assert!(cx.debug_bounds("plugins-empty").is_none());
}
