use scriba_app::i18n::t;
use scriba_app::settings::AgentAccess;
use scriba_app::views::agents::choose_access;
use scriba_core::vault::vault_key;

use super::plugins::turn;
use super::settings_search::{search, settings_state};
use super::*;

/// A linha existe se a busca pelo título acha algo.
fn has_agent_row(shell: &Shell, cx: &mut VisualTestContext) -> bool {
    let state = settings_state(shell, cx);
    search(&state, cx, &t("settings.agent_access"));
    cx.debug_bounds("settings-no-results").is_none()
}

#[gpui_kit::test]
fn choosing_read_saves_it_under_the_canonical_vault_key(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    assert!(has_agent_row(&shell, cx));
    cx.update(|_, cx| choose_access(dir.path(), "read", cx));
    let key = vault_key(dir.path()).unwrap();
    let access = cx.update(|_, cx| app::settings(cx).agent_access.get(&key).copied());
    assert_eq!(access, Some(AgentAccess::Read));
}

#[gpui_kit::test]
fn the_row_leaves_and_comes_back_with_the_plugin(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    cx.update(|_, cx| choose_access(dir.path(), "read", cx));

    turn(cx, "agents", false);
    assert!(!has_agent_row(&shell, cx));

    turn(cx, "agents", true);
    assert!(has_agent_row(&shell, cx));
    // O acesso escolhido fica guardado.
    let access = cx.update(|_, cx| app::settings(cx).access_for(dir.path()));
    assert_eq!(access, AgentAccess::Read);
    assert_eq!(content(&dir, "a.md"), "x\n");
}

#[gpui_kit::test]
fn a_standalone_vault_has_no_row(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let other = vault(&[("b.md", "")]);
    let root = other.path().to_owned();
    cx.update(|window, cx| {
        shell.update(cx, |shell, cx| {
            shell.switch_vault(root, VaultMode::Standalone, None, window, cx)
        });
    });
    settle(cx);
    assert!(!has_agent_row(&shell, cx));
}
