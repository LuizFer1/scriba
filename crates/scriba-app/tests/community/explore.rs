//! O catálogo na aba Comunidade: explorar, buscar, ler o README e instalar.

use serde_json::json;

use super::blocks::{click, mirror};
use super::published::*;
use super::*;

/// Uma configuração sem nada instalado, com o espelho para publicar.
fn nothing_installed() -> Config {
    let mut config = mirror("");
    config.records.plugins.clear();
    config.on.clear();
    config
}

/// A aba aberta, com a resposta do catálogo na tela.
fn explore<'a>(
    config: &Config,
    server: &Server,
    cx: &'a mut TestAppContext,
) -> (TempDir, Shell, &'a mut VisualTestContext) {
    let (dir, shell, cx) = open_from(config, server, cx);
    open_tab(&shell, cx);
    answered(cx);
    (dir, shell, cx)
}

fn answered(cx: &mut VisualTestContext) {
    until(cx, |cx| {
        plugins(cx).read_with(cx, |community, _| !community.is_looking())
    });
    settle(cx);
}

#[gpui_kit::test]
fn a_published_plugin_is_read_about_and_installed(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = nothing_installed();
    server.publish(&config, "1.2.0", "", &[]);
    let (_dir, _shell, cx) = explore(&config, &server, cx);
    assert!(has(cx, "community-none") && has(cx, "community-get-espelho"));
    // Antes de escolher, nada além do índice é baixado.
    assert_eq!(server.asked("espelho-1.2.0.md"), 0);
    click(cx, "community-published-espelho");
    assert!(has(cx, "community-card-espelho"));
    until(cx, |cx| has(cx, "community-readme"));
    assert_eq!(server.asked("espelho-1.2.0.md"), 1);
    assert_eq!(server.asked("espelho-1.2.0.zip"), 0);
    assert!(!has(cx, "community-uninstall"), "ainda não está instalado");
    click(cx, "community-get-espelho");
    until(cx, |cx| has(cx, "plugin-install"));
    click(cx, "plugin-install-ok");
    until(cx, |cx| running(cx).as_deref() == Some("1.2.0"));
    settle(cx);
    assert!(has(cx, "community-row-espelho") && has(cx, "community-has-espelho"));
    assert!(!has(cx, "community-get-espelho"));
    assert!(has(cx, "community-uninstall"));
}

#[gpui_kit::test]
fn the_search_looks_at_the_name_the_summary_and_the_author(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = nothing_installed();
    let mut entry = server.entry(&config, "1.0.0", "");
    entry["manifest"]["name"] = json!({ "en": "Mirror", "pt-BR": "Espelho mágico" });
    entry["manifest"]["author"] = json!("Fulana");
    server.index(json!([entry]), &[]);
    let (_dir, _shell, cx) = explore(&config, &server, cx);
    for (typed, found) in [("MAGICO", true), ("fulana", true), ("zebra", false)] {
        click(cx, "community-search");
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input(typed);
        settle(cx);
        assert_eq!(has(cx, "community-published-espelho"), found, "{typed}");
        assert_eq!(has(cx, "community-nothing-found"), !found, "{typed}");
    }
}

#[gpui_kit::test]
fn without_an_answer_the_list_says_why_and_tries_again(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = nothing_installed();
    let (_dir, _shell, cx) = explore(&config, &server, cx);
    assert!(has(cx, "community-catalog-trouble"));
    server.publish(&config, "1.0.0", "", &[]);
    click(cx, "community-look-again");
    answered(cx);
    assert!(!has(cx, "community-catalog-trouble"));
    assert!(has(cx, "community-published-espelho"));
}

/// Um índice vencido mostra o que há, mas não instala: não se sabe o que foi
/// bloqueado depois dele.
#[gpui_kit::test]
fn an_expired_index_shows_and_does_not_install(cx: &mut TestAppContext) {
    let server = Server::start();
    let config = nothing_installed();
    let entry = server.entry(&config, "1.0.0", "\"network:a.com\"");
    server.put("index.signed", index(1, -1, json!([entry]), &[]));
    let (_dir, _shell, cx) = explore(&config, &server, cx);
    assert!(has(cx, "community-published-espelho"));
    assert!(has(cx, "community-label-network"));
    assert!(has(cx, "community-catalog-trouble"));
    assert!(!has(cx, "community-get-espelho"));
}

#[gpui_kit::test]
fn a_blocked_version_is_not_offered(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = nothing_installed();
    server.publish(&config, "1.0.0", "", &["1.0.0"]);
    let (_dir, _shell, cx) = explore(&config, &server, cx);
    assert!(!has(cx, "community-published-espelho"));
}

#[gpui_kit::test]
fn one_that_needs_a_newer_scriba_says_so(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = nothing_installed();
    let mut entry = server.entry(&config, "1.0.0", "");
    entry["manifest"]["api"] = json!("99.0");
    server.index(json!([entry]), &[]);
    let (_dir, _shell, cx) = explore(&config, &server, cx);
    assert!(has(cx, "community-newer-espelho"));
    assert!(!has(cx, "community-get-espelho"));
}

/// Sem catálogo configurado, a aba é só a dos instalados.
#[gpui_kit::test]
fn without_a_catalog_there_is_nothing_to_explore(cx: &mut TestAppContext) {
    let config = nothing_installed();
    let (_dir, shell, cx) = super::blocks::open_with(&config, cx, &NOTE);
    open_tab(&shell, cx);
    assert!(has(cx, "community-none") && !has(cx, "community-search"));
}

#[gpui_kit::test]
fn an_installed_plugin_shows_as_installed(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = from_catalog("");
    server.publish(&config, "1.0.0", "", &[]);
    let (_dir, _shell, cx) = explore(&config, &server, cx);
    assert!(has(cx, "community-has-espelho") && !has(cx, "community-get-espelho"));
    click(cx, "community-published-espelho");
    assert!(has(cx, "community-uninstall"));
}

/// A lista mostra o que a versão instalada alcança, e não o que a nova quer.
#[gpui_kit::test]
fn the_tags_of_an_installed_plugin_are_of_what_was_accepted(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = from_catalog("");
    server.publish(&config, "2.0.0", "\"notes:read\", \"network:a.com\"", &[]);
    let (_dir, _shell, cx) = explore(&config, &server, cx);
    assert!(!has(cx, "community-label-network"));
}
