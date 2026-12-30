//! A aba Comunidade da página Plugins: liberar, instalar de uma pasta,
//! recarregar, rever permissões, desinstalar e ver o registro.

use gpui_kit::{px, size};
use scriba_app::plugins::{is_on, turn_off};
use scriba_app::settings_page::SettingsView;
use scriba_community::LoadError;
use scriba_community::records::data_file;
use scriba_plugin_api::Block;
use scriba_plugin_community::install_from;

use super::blocks::{MIRROR, click, mirror, mirror_with, note, open_with, shown, wait_for};
use super::*;

const NOTE: [(&str, &str); 1] = [("a.md", "a")];

fn has(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.debug_bounds(selector).is_some()
}

fn open_tab(shell: &Shell, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.open_settings(SettingsView::show_community_plugins, window, cx);
        });
    });
    settle(cx);
}

/// Os plugins gravados no disco.
fn saved(config: &Config) -> Records {
    Records::load(config.dir.path())
}

/// Uma configuração sem nada instalado, com o espelho escrito numa pasta.
fn not_installed(permissions: &str) -> Config {
    let mut config = mirror(permissions);
    config.records.plugins.clear();
    config.on.clear();
    config
}

fn install(cx: &mut VisualTestContext, folder: PathBuf, selector: &'static str) {
    cx.update(|_, cx| install_from(folder, cx));
    until(cx, |cx| has(cx, selector));
}

fn loaded(cx: &mut VisualTestContext) -> bool {
    plugins(cx).read_with(cx, |community, _| community.loaded(MIRROR).is_some())
}

fn log(cx: &mut VisualTestContext) -> Vec<String> {
    let log = plugins(cx).read_with(cx, |community, _| community.log(MIRROR));
    log.lines().into_iter().map(|line| line.text).collect()
}

fn rewrite_manifest(config: &Config, from: &str, to: &str) {
    let manifest = config.folder(MIRROR).join("manifest.json");
    let text = std::fs::read_to_string(&manifest).unwrap();
    assert!(text.contains(from));
    std::fs::write(&manifest, text.replace(from, to)).unwrap();
}

#[gpui_kit::test]
fn nothing_is_offered_until_the_person_allows_it(cx: &mut TestAppContext) {
    let mut config = mirror("");
    config.records.allowed = false;
    let vault = vault(&NOTE);
    let (shell, cx) = config.open(cx, vault.path());
    open_tab(&shell, cx);
    assert!(!has(cx, "community-install-folder") && !has(cx, "community-row-espelho"));
    click(cx, "community-allow");
    until(cx, |cx| has(cx, "community-row-espelho"));
    assert!(loaded(cx) && saved(&config).allowed);
    assert!(!has(cx, "community-allow") && has(cx, "community-install-folder"));
    click(cx, "community-disallow");
    assert!(!loaded(cx) && !saved(&config).allowed);
    assert!(
        saved(&config).plugins.contains_key(MIRROR),
        "só para de rodar"
    );
}

#[gpui_kit::test]
fn the_official_tab_stays_the_first(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &NOTE);
    open_tab(&shell, cx);
    assert!(has(cx, "community-row-espelho") && !has(cx, "plugin-row-search"));
    click(cx, "plugins-tab-official");
    assert!(!has(cx, "community-row-espelho") && has(cx, "plugin-row-search"));
    click(cx, "plugins-tab-community");
    assert!(has(cx, "community-row-espelho"));
}

#[gpui_kit::test]
fn a_folder_is_installed_only_after_the_person_agrees(cx: &mut TestAppContext) {
    let config = not_installed("\"notes:read\"");
    let vault = vault(&NOTE);
    let (shell, cx) = config.open(cx, vault.path());
    open_tab(&shell, cx);
    assert!(has(cx, "community-none"));
    install(cx, config.folder(MIRROR), "plugin-install");
    assert!(has(cx, "plugin-may-read") && has(cx, "plugin-no-network"));
    assert!(!has(cx, "plugin-may-send") && !loaded(cx));
    click(cx, "plugin-install-cancel");
    assert!(!has_dialog(cx) && saved(&config).plugins.is_empty());

    install(cx, config.folder(MIRROR), "plugin-install");
    click(cx, "plugin-install-ok");
    until(cx, |cx| has(cx, "community-row-espelho"));
    assert!(cx.update(|_, cx| is_on(cx, "community.espelho")));
    let record = saved(&config).plugins.remove(MIRROR).unwrap();
    assert_eq!(record.origin, Origin::Folder(config.folder(MIRROR)));
    assert_eq!(record.permissions.len(), 1);
    assert!(call(cx, MIRROR, Message::Block(Block::new(MIRROR, "a"))).is_ok());
}

#[gpui_kit::test]
fn who_reads_notes_and_uses_the_internet_has_a_warning(cx: &mut TestAppContext) {
    let config = not_installed("\"notes:write\", \"network:api.exemplo.com\"");
    let vault = vault(&NOTE);
    let (_shell, cx) = config.open(cx, vault.path());
    install(cx, config.folder(MIRROR), "plugin-install");
    assert!(has(cx, "plugin-may-write") && has(cx, "plugin-may-connect"));
    assert!(has(cx, "plugin-may-send"));
}

#[gpui_kit::test]
fn a_folder_without_a_plugin_is_refused_with_the_reason(cx: &mut TestAppContext) {
    let config = not_installed("");
    std::fs::remove_file(config.folder(MIRROR).join("plugin.wasm")).unwrap();
    let vault = vault(&NOTE);
    let (_shell, cx) = config.open(cx, vault.path());
    install(cx, config.folder(MIRROR), "plugin-not-installed");
    assert!(saved(&config).plugins.is_empty());
}

/// Um WASM que não roda nem chega à pergunta.
#[gpui_kit::test]
fn a_plugin_that_does_not_run_is_refused(cx: &mut TestAppContext) {
    let config = not_installed("");
    std::fs::write(config.folder(MIRROR).join("plugin.wasm"), "nada").unwrap();
    let vault = vault(&NOTE);
    let (_shell, cx) = config.open(cx, vault.path());
    install(cx, config.folder(MIRROR), "plugin-not-installed");
}

#[gpui_kit::test]
fn installing_again_keeps_the_options(cx: &mut TestAppContext) {
    let options = r#""options": [
        {"id": "nome", "type": "text", "default": "Ana", "title": {"en": "Name"}}]"#;
    let mut config = mirror_with("", options);
    let record = config.records.plugins.get_mut(MIRROR).unwrap();
    record.options.insert("nome".to_owned(), "Bia".into());
    let (_dir, _shell, cx) = open_with(&config, cx, &NOTE);
    install(cx, config.folder(MIRROR), "plugin-install");
    click(cx, "plugin-install-ok");
    let record = saved(&config).plugins.remove(MIRROR).unwrap();
    assert_eq!(record.options["nome"], "Bia");
}

#[gpui_kit::test]
fn a_reload_brings_the_new_version_and_keeps_the_log(cx: &mut TestAppContext) {
    let config = mirror("");
    let (_dir, shell, cx) = open_with(&config, cx, &NOTE);
    open_tab(&shell, cx);
    let before = log(cx);
    assert_eq!(before.len(), 1, "{before:?}");
    click(cx, "community-row-espelho");
    click(cx, "community-reload");
    until(cx, |cx| log(cx).len() == 2);
    assert!(log(cx)[1].starts_with("recarregado em"), "{:?}", log(cx));
    assert!(loaded(cx));
}

#[gpui_kit::test]
fn a_file_that_changes_in_the_folder_reloads_the_plugin(cx: &mut TestAppContext) {
    let config = mirror("");
    let (_dir, _shell, cx) = open_with(&config, cx, &NOTE);
    let version = |cx: &mut VisualTestContext| {
        plugins(cx).read_with(cx, |community, _| {
            let loaded = community.loaded(MIRROR);
            loaded.map(|loaded| loaded.package.manifest.version.to_string())
        })
    };
    assert_eq!(version(cx).as_deref(), Some("1.0.0"));
    rewrite_manifest(&config, "\"version\": \"1.0.0\"", "\"version\": \"1.1.0\"");
    until(cx, |cx| {
        cx.executor().advance_clock(Duration::from_millis(100));
        version(cx).as_deref() == Some("1.1.0")
    });
}

#[gpui_kit::test]
fn a_version_that_asks_for_more_waits_for_the_person(cx: &mut TestAppContext) {
    let config = mirror("");
    let (_dir, shell, cx) = open_with(&config, cx, &NOTE);
    open_tab(&shell, cx);
    rewrite_manifest(
        &config,
        "\"permissions\": []",
        "\"permissions\": [\"notes:write\"]",
    );
    click(cx, "community-row-espelho");
    click(cx, "community-reload");
    until(cx, |cx| {
        plugins(cx).read_with(cx, |community, _| {
            matches!(community.refused(MIRROR), Some(LoadError::Asks(_)))
        })
    });
    settle(cx);
    assert!(!loaded(cx) && has(cx, "community-row-espelho"));
    // Mesmo sem carregar, vale o nome que ele tinha.
    let name = plugins(cx).read_with(cx, |community, _| community.name(MIRROR));
    assert_eq!(name, "Espelho");
    click(cx, "community-review");
    until(cx, |cx| has(cx, "plugin-asks-more"));
    assert!(has(cx, "plugin-may-write"));
    click(cx, "plugin-allow-ok");
    until(cx, loaded);
    let record = saved(&config).plugins.remove(MIRROR).unwrap();
    assert_eq!(record.permissions.len(), 1);
}

/// Com a internet, um bloco novo leva para fora o que se escreve nele.
#[gpui_kit::test]
fn a_new_block_of_who_uses_the_internet_waits_for_the_person(cx: &mut TestAppContext) {
    let mut config = mirror("\"network:a.com\"");
    config.records.plugins.get_mut(MIRROR).unwrap().blocks = ["outro".to_owned()].into();
    let dir = vault(&NOTE);
    let (shell, cx) = config.open(cx, dir.path());
    open_tab(&shell, cx);
    settle(cx);
    assert!(!loaded(cx));
    click(cx, "community-row-espelho");
    click(cx, "community-review");
    until(cx, |cx| has(cx, "plugin-asks-blocks"));
    click(cx, "plugin-allow-ok");
    until(cx, loaded);
    let record = saved(&config).plugins.remove(MIRROR).unwrap();
    assert!(record.blocks.contains(MIRROR));
}

#[gpui_kit::test]
fn uninstalling_erases_what_is_the_plugins_and_not_the_folder(cx: &mut TestAppContext) {
    let config = mirror("");
    let (_dir, shell, cx) = open_with(&config, cx, &NOTE);
    // Ele guarda algo ao iniciar.
    let data = data_file(config.dir.path(), MIRROR);
    until(cx, |_| data.exists());
    open_tab(&shell, cx);
    click(cx, "community-row-espelho");
    click(cx, "community-uninstall");
    assert!(has(cx, "plugin-uninstall") && loaded(cx));
    click(cx, "plugin-uninstall-ok");
    assert!(!loaded(cx) && !has(cx, "community-row-espelho"));
    assert!(saved(&config).plugins.is_empty());
    assert!(!cx.update(|_, cx| is_on(cx, "community.espelho")));
    until(cx, |_| !data.exists());
    assert!(config.folder(MIRROR).join("plugin.wasm").exists());
}

#[gpui_kit::test]
fn the_switch_turns_the_plugin_off(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &NOTE);
    open_tab(&shell, cx);
    let on = |cx: &mut VisualTestContext| cx.update(|_, cx| is_on(cx, "community.espelho"));
    assert!(on(cx));
    click(cx, "community-switch-espelho");
    assert!(!on(cx));
    click(cx, "community-switch-espelho");
    assert!(on(cx));
}

#[gpui_kit::test]
fn a_message_written_with_the_log_open_shows_up(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &NOTE);
    open_tab(&shell, cx);
    click(cx, "community-row-espelho");
    let log = plugins(cx).read_with(cx, |community, _| community.log(MIRROR));
    log.write("cheguei");
    until(cx, |cx| {
        cx.executor().advance_clock(Duration::from_millis(500));
        settle(cx);
        has(cx, "plugin-log-cheguei")
    });
}

#[gpui_kit::test]
fn the_notice_of_a_plugin_that_broke_leads_to_its_log(cx: &mut TestAppContext) {
    let mut config = mirror("");
    write_example("barras", &config.folder("barras"));
    config.accept("barras");
    let (_dir, _shell, cx) = open_with(&config, cx, &NOTE);
    for _ in 0..3 {
        call(cx, MIRROR, Message::Block(Block::new(MIRROR, "panic"))).unwrap_err();
    }
    until(cx, |cx| has(cx, "plugin-off-log"));
    // O aviso entra deslizando.
    std::thread::sleep(Duration::from_millis(400));
    wait(cx, 1);
    click(cx, "plugin-off-log");
    assert!(has(cx, "plugin-log"));
    assert!(has(cx, "community-card-espelho"));
}

#[gpui_kit::test]
fn a_plugin_that_is_off_stays_in_the_list(cx: &mut TestAppContext) {
    let (_dir, shell, cx) = open_with(&mirror(""), cx, &NOTE);
    cx.update(|_, cx| turn_off(cx, "community.espelho"));
    open_tab(&shell, cx);
    assert!(has(cx, "community-row-espelho"));
}

/// A pasta some, por exemplo no meio de uma compilação, e volta.
#[gpui_kit::test]
fn a_folder_that_comes_back_brings_the_plugin_back(cx: &mut TestAppContext) {
    let config = mirror("");
    let (_dir, shell, cx) = open_with(&config, cx, &NOTE);
    open_tab(&shell, cx);
    let wasm = config.folder(MIRROR).join("plugin.wasm");
    let bytes = std::fs::read(&wasm).unwrap();
    std::fs::remove_file(&wasm).unwrap();
    let after_a_pause = |cx: &mut VisualTestContext| {
        cx.executor().advance_clock(Duration::from_millis(100));
        settle(cx);
        loaded(cx)
    };
    until(cx, |cx| !after_a_pause(cx));
    assert!(has(cx, "community-row-espelho") && !has(cx, "community-switch-espelho"));
    std::fs::write(&wasm, bytes).unwrap();
    until(cx, after_a_pause);
}

#[gpui_kit::test]
fn a_reload_draws_the_blocks_with_the_new_code(cx: &mut TestAppContext) {
    let config = mirror("");
    let notes = [("nota.md", &*note(MIRROR, "guardado"))];
    let (_dir, shell, cx) = open_with(&config, cx, &notes);
    wait_for(&shell, cx, "[1,null]");
    settle(cx);
    open_tab(&shell, cx);
    click(cx, "community-row-espelho");
    click(cx, "community-reload");
    testing::open_note(&shell, cx, "nota.md");
    until(cx, |cx| {
        cx.executor().advance_clock(Duration::from_millis(300));
        shown(&shell, cx).contains("[2,null]")
    });
}

#[gpui_kit::test]
fn the_header_fits_a_narrow_window(cx: &mut TestAppContext) {
    let config = mirror("");
    let (_dir, shell, cx) = open_with(&config, cx, &NOTE);
    open_tab(&shell, cx);
    let bounds = |cx: &mut VisualTestContext, name| cx.debug_bounds(name).expect(name);
    let widths = (16..26).map(|step| px(step as f32 * 50.));
    for width in widths.clone() {
        cx.simulate_resize(size(width, px(800.)));
        settle(cx);
        let tab = bounds(cx, "plugins-tab-community");
        let install = bounds(cx, "community-install-folder");
        assert!(!tab.intersects(&install), "{width:?}");
    }
    click(cx, "plugins-tab-official");
    for width in widths {
        cx.simulate_resize(size(width, px(800.)));
        settle(cx);
        let tab = bounds(cx, "plugins-tab-community");
        let filter = bounds(cx, "plugins-filter");
        assert!(!tab.intersects(&filter), "{width:?}");
        assert!(filter.size.width >= px(160.), "{width:?} {filter:?}");
    }
}
