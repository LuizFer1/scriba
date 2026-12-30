//! O catálogo no aplicativo: instalar, atualizar, bloquear, e as respostas que
//! chegam tarde.

use scriba_app::plugins::{is_on, turn_on};
use scriba_community::records::package_file;
use scriba_community::{Failure, LoadError};
use scriba_core::update::Version;
use scriba_plugin_community::install_published;
use serde_json::json;

use super::blocks::{MIRROR, click, mirror};
use super::published::*;
use super::*;

fn is_blocked(cx: &mut VisualTestContext) -> bool {
    plugins(cx).read_with(cx, |community, _| {
        matches!(community.refused(MIRROR), Some(LoadError::Blocked(_)))
    })
}

#[gpui_kit::test]
fn nothing_is_asked_before_it_is_needed(cx: &mut TestAppContext) {
    let mut server = Server::start();
    // Instalado de uma pasta: o catálogo não tem nada a dizer sobre ele.
    let config = mirror("");
    server.publish(&config, "1.0.0", "", &[]);
    let (_dir, shell, cx) = open_from(&config, &server, cx);
    cx.executor()
        .advance_clock(Duration::from_secs(7 * 60 * 60));
    settle(cx);
    assert_eq!(server.asked("index.signed"), 0);
    open_tab(&shell, cx);
    until(cx, |cx| {
        plugins(cx).read_with(cx, |community, _| community.catalog().is_some())
    });
    assert_eq!(server.asked("index.signed"), 1);
}

#[gpui_kit::test]
fn a_published_plugin_installs_after_the_question(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let mut config = mirror("");
    config.records.plugins.clear();
    config.on.clear();
    server.publish(&config, "1.2.0", "\"notes:read\"", &[]);
    let (_dir, _shell, cx) = open_from(&config, &server, cx);
    look(cx);
    cx.update(|_, cx| install_published(MIRROR, cx));
    until(cx, |cx| has(cx, "plugin-install"));
    assert!(has(cx, "plugin-may-read"));
    // Nada se baixa antes da resposta.
    assert_eq!(server.asked("espelho-1.2.0.zip"), 0);
    click(cx, "plugin-install-ok");
    until(cx, |cx| running(cx).as_deref() == Some("1.2.0"));
    let record = Records::load(config.dir.path()).plugins.remove(MIRROR);
    assert_eq!(record.unwrap().origin, Origin::Catalog);
    assert!(cx.update(|_, cx| is_on(cx, "community.espelho")));
}

#[gpui_kit::test]
fn an_altered_package_leaves_nothing_behind(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let mut config = mirror("");
    config.records.plugins.clear();
    server.publish(&config, "1.2.0", "", &[]);
    let (_, other) = packed(&config, "1.2.0", "\"notes:write\"");
    server.put("espelho-1.2.0.zip", other);
    let (_dir, _shell, cx) = open_from(&config, &server, cx);
    look(cx);
    cx.update(|_, cx| install_published(MIRROR, cx));
    until(cx, |cx| has(cx, "plugin-install"));
    click(cx, "plugin-install-ok");
    until(cx, |cx| has(cx, "plugin-not-from-catalog"));
    assert!(Records::load(config.dir.path()).plugins.is_empty());
    assert!(!config.dir.path().join("plugins").exists());
}

#[gpui_kit::test]
fn a_version_that_asks_for_nothing_more_arrives_by_itself(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let mut config = from_catalog("\"notes:read\"");
    let record = config.records.plugins.get_mut(MIRROR).unwrap();
    record.options.insert("x".into(), json!(1));
    server.publish(&config, "1.1.0", "\"notes:read\"", &[]);
    let (_dir, _shell, cx) = open_from(&config, &server, cx);
    // Com um do catálogo, a consulta vem ao abrir.
    until(cx, |cx| running(cx).as_deref() == Some("1.1.0"));
    let record = Records::load(config.dir.path())
        .plugins
        .remove(MIRROR)
        .unwrap();
    assert_eq!(record.version, Version::new(1, 1, 0));
    assert!(record.options.contains_key("x"));
    let old = package_file(config.dir.path(), MIRROR, &Version::new(1, 0, 0));
    assert!(!old.exists());
    // E de novo a cada seis horas.
    let before = server.asked("index.signed");
    server.publish(&config, "1.1.1", "", &[]);
    cx.executor()
        .advance_clock(Duration::from_secs(6 * 60 * 60 + 1));
    until(cx, |cx| running(cx).as_deref() == Some("1.1.1"));
    assert_eq!(server.asked("index.signed"), before + 1);
}

#[gpui_kit::test]
fn a_version_that_wants_more_waits_with_the_old_one_working(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = from_catalog("");
    server.publish(&config, "2.0.0", "\"notes:read\"", &[]);
    let (_dir, shell, cx) = open_from(&config, &server, cx);
    look(cx);
    assert_eq!(running(cx).as_deref(), Some("1.0.0"));
    assert_eq!(server.asked("espelho-2.0.0.zip"), 0);
    open_tab(&shell, cx);
    click(cx, "community-review");
    until(cx, |cx| has(cx, "plugin-asks-more"));
    assert!(has(cx, "plugin-may-read"));
    click(cx, "plugin-allow-cancel");
    assert_eq!(running(cx).as_deref(), Some("1.0.0"));
    click(cx, "community-review");
    until(cx, |cx| has(cx, "plugin-asks-more"));
    click(cx, "plugin-allow-ok");
    until(cx, |cx| running(cx).as_deref() == Some("2.0.0"));
}

#[gpui_kit::test]
fn a_blocked_version_stops_and_stays_stopped(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = from_catalog("");
    server.publish(&config, "1.0.0", "", &[]);
    let (_dir, _shell, cx) = open_from(&config, &server, cx);
    look(cx);
    assert_eq!(running(cx).as_deref(), Some("1.0.0"));
    server.publish(&config, "1.0.0", "", &["1.0.0"]);
    look(cx);
    assert!(is_blocked(cx) && running(cx).is_none());
    assert!(has(cx, "plugin-blocked"));
    cx.update(|_, cx| turn_on(cx, "community.espelho"));
    settle(cx);
    let start = call(cx, MIRROR, Message::Start);
    assert!(matches!(start, Err(Failure::Stopped)));
    // Ler de novo também não o traz de volta.
    plugins(cx).update(cx, |community, cx| community.load(cx));
    settle(cx);
    until(cx, is_blocked);
    // Um bloqueio retirado o traz de volta.
    server.publish(&config, "1.0.0", "", &[]);
    look(cx);
    until(cx, |cx| running(cx).as_deref() == Some("1.0.0"));
    // Se volta, a correção chega sozinha.
    server.publish(&config, "1.0.0", "", &["1.0.0"]);
    look(cx);
    assert!(is_blocked(cx));
    server.publish(&config, "1.0.1", "", &["1.0.0"]);
    look(cx);
    until(cx, |cx| running(cx).as_deref() == Some("1.0.1"));
}

/// Sem internet, vale o último índice que se viu.
#[gpui_kit::test]
fn a_block_holds_without_the_internet(cx: &mut TestAppContext) {
    let server = Server::start();
    let config = from_catalog("");
    let kept = index(7, 30, json!([]), &["1.0.0"]);
    std::fs::write(config.dir.path().join("catalog.signed"), kept).unwrap();
    let dir = vault(&NOTE);
    server.choose(cx);
    let (_shell, cx) = config.open(cx, dir.path());
    until(cx, is_blocked);
    look(cx);
    assert!(is_blocked(cx) && running(cx).is_none());
}

/// Faz `act` assim que `when` vale, antes de qualquer resposta chegar.
fn as_soon_as(
    cx: &mut VisualTestContext,
    when: impl Fn(&Community) -> bool + 'static,
    act: impl Fn(&mut Community, &mut gpui_kit::Context<Community>) + 'static,
) {
    let community = plugins(cx);
    let done = std::cell::Cell::new(false);
    cx.update(|_, cx| {
        cx.observe(&community, move |community, cx| {
            if !done.get() && when(community.read(cx)) {
                done.set(true);
                community.update(cx, |community, cx| act(community, cx));
            }
        })
        .detach();
    });
}

#[gpui_kit::test]
fn what_arrives_after_uninstalling_is_thrown_away(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = from_catalog("");
    let (_dir, _shell, cx) = open_from(&config, &server, cx);
    server.publish(&config, "1.1.0", "", &[]);
    as_soon_as(
        cx,
        |community| community.is_fetching(MIRROR),
        |community, cx| community.uninstall(MIRROR, cx),
    );
    look(cx);
    until(cx, |cx| {
        plugins(cx).read_with(cx, |community, _| !community.is_fetching(MIRROR))
    });
    assert_eq!(server.asked("espelho-1.1.0.zip"), 1);
    assert!(Records::load(config.dir.path()).plugins.is_empty());
    assert!(!config.dir.path().join("plugins").join(MIRROR).exists());
}

#[gpui_kit::test]
fn an_index_that_arrives_after_turning_all_off_loads_nothing(cx: &mut TestAppContext) {
    let mut server = Server::start();
    let config = from_catalog("");
    let (_dir, _shell, cx) = open_from(&config, &server, cx);
    server.publish(&config, "1.1.0", "", &[]);
    as_soon_as(cx, Community::is_looking, |community, cx| {
        community.allow(false, cx);
    });
    look(cx);
    settle(cx);
    assert_eq!(running(cx), None);
    assert_eq!(server.asked("espelho-1.1.0.zip"), 0);
}
