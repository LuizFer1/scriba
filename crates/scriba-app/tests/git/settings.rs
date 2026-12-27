//! A página "Git" das configurações, e o que ela grava.

use gpui_kit::component::WindowExt as _;
use scriba_app::settings_page::SettingsView;
use scriba_plugin_git::Identity;

use super::*;

/// Abre as configurações na primeira página que mostra `selector`.
fn open_git_page(shell: &Shell, cx: &mut VisualTestContext, selector: &'static str) {
    run_from_palette(cx, "cmd.settings");
    let view = cx.update(|window, cx| shell.update(cx, |w, cx| w.view("settings", window, cx)));
    let view = view.unwrap().downcast::<SettingsView>().ok().unwrap();
    for page in 0..20 {
        cx.update(|_, cx| view.update(cx, |view, cx| view.select(page, cx)));
        settle(cx);
        if shown(cx, selector) {
            return;
        }
    }
    panic!("nenhuma página mostra {selector}");
}

fn choices(cx: &mut VisualTestContext) -> serde_json::Value {
    cx.update(|_, cx| scriba_app::app::settings(cx).unknown["git"].clone())
}

/// Troca o texto do campo em foco.
fn retype(cx: &mut VisualTestContext, text: &str) {
    keys(cx, "ctrl-a");
    type_text(cx, text);
}

fn asking(cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| window.has_active_dialog(cx))
}

#[gpui_kit::test]
fn the_switches_choose_for_the_open_vault(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let key = vault_key(&rig.root.path().join("a")).unwrap();
    open_git_page(&shell, cx, "git-settings-auto");
    assert!(shown(cx, "git-settings-signer"));
    assert!(shown(cx, "git-settings-address"));
    assert!(!shown(cx, "git-settings-every"));

    click(cx, "git-settings-auto");
    assert_eq!(choices(cx)["auto"][&key], json!(15));
    assert!(shown(cx, "git-settings-every"));
    click(cx, "git-settings-auto");
    assert_eq!(choices(cx)["auto"], json!({}));

    click(cx, "git-settings-open");
    assert_eq!(choices(cx)["on_open"], json!([key]));
}

#[gpui_kit::test]
fn leaving_removes_only_the_authorization(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    let a = git_testing::isolated(&vault, rig.root.path());
    let before = head(&a);
    open_git_page(&shell, cx, "git-settings-leave");

    click(cx, "git-settings-leave");

    assert_eq!(choices(cx)["vaults"], json!([]));
    assert_eq!(repository(cx), Repository::Unauthorized);
    assert!(shown(cx, "git-settings-use"));
    assert!(!shown(cx, "git-settings-signer"));
    assert_eq!(head(&a), before);
    assert_eq!(notes(&vault), ["um\n"]);

    click(cx, "git-settings-use");
    assert!(shown(cx, "git-settings-leave"));
}

#[gpui_kit::test]
fn signing_from_the_page_saves_without_syncing(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    let a = git_testing::isolated(&vault, rig.root.path());
    write(&vault, "meu.md", "daqui\n");
    let before = head(&a);
    open_git_page(&shell, cx, "git-settings-signer");

    click(cx, "git-settings-signer");
    // O foco está no nome, já preenchido.
    retype(cx, "Bia");
    click(cx, "git-sign");

    assert!(!asking(cx));
    let signer = Identity {
        name: "Bia".to_owned(),
        email: "ana@exemplo.org".to_owned(),
    };
    assert_eq!(a.identity().unwrap(), Some(signer));
    assert_eq!(head(&a), before);
}

#[gpui_kit::test]
fn the_address_is_written_only_when_changed(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    let a = git_testing::isolated(&vault, rig.root.path());
    let secret = "https://ana:senha@exemplo.org/notas.git";
    run(&a, &["remote", "set-url", "origin", secret]);
    run_from_palette(cx, "cmd.git_panel");
    open_git_page(&shell, cx, "git-settings-address");
    let url = |a: &Git| run(a, &["config", "--get", "remote.origin.url"]);

    // O campo mostra o endereço sem a senha: salvar assim não a perde.
    click(cx, "git-settings-address");
    click(cx, "git-address-save");
    assert!(!asking(cx));
    assert_eq!(url(&a), secret);

    // O que se sabia das sincronizações era do endereço de antes.
    run(&a, &["remote", "set-url", "origin", "../servidor.git"]);
    run_from_palette(cx, "cmd.git_sync");
    assert!(service(cx, |service| service.last_sync().is_some()));
    open_git_page(&shell, cx, "git-settings-address");
    click(cx, "git-settings-address");
    retype(cx, "git@exemplo.org:outras.git");
    click(cx, "git-address-save");
    assert!(!asking(cx));
    assert_eq!(url(&a), "git@exemplo.org:outras.git");
    assert!(service(cx, |service| service.last_sync().is_none()));
    // O servidor novo ainda não recebeu nada.
    assert!(pending(cx).1 > 0);
    assert!(shown(cx, "status-git-pending"));
}

#[gpui_kit::test]
fn an_address_is_not_saved_during_a_sync(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let a = git_testing::isolated(&rig.root.path().join("a"), rig.root.path());
    let url = run(&a, &["config", "--get", "remote.origin.url"]);
    open_git_page(&shell, cx, "git-settings-address");
    click(cx, "git-settings-address");
    retype(cx, "git@exemplo.org:outras.git");

    // Sozinha, ela não tira o aviso ao terminar.
    sync_alone(&shell, cx);
    keys(cx, "enter");
    settle(cx);

    assert!(asking(cx));
    assert!(shown(cx, "git-warn-not-saved"));
    assert!(!shown(cx, "git-warning-action"));
    assert_eq!(run(&a, &["config", "--get", "remote.origin.url"]), url);
}

#[gpui_kit::test]
fn a_new_address_forgets_why_the_old_one_stopped(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let a = git_testing::isolated(&rig.root.path().join("a"), rig.root.path());
    let gone = rig.root.path().join("sumiu.git");
    run(&a, &["remote", "set-url", "origin", gone.to_str().unwrap()]);
    run_from_palette(cx, "cmd.git_sync");
    assert!(service(cx, |service| service.stop().is_some()));
    assert!(shown(cx, "git-warn-offline"));
    open_git_page(&shell, cx, "git-settings-address");

    click(cx, "git-settings-address");
    retype(cx, "git@exemplo.org:outras.git");
    click(cx, "git-address-save");
    wait(cx, 2);

    assert!(service(cx, |service| service.stop().is_none()));
    assert!(!shown(cx, "git-warn-offline"));
}

#[gpui_kit::test]
fn a_refused_address_stays_in_the_form_and_syncs_nothing(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    let a = git_testing::isolated(&vault, rig.root.path());
    write(&vault, "meu.md", "daqui\n");
    let (before, remote) = (head(&a), head(&server(rig.root.path())));
    let url = run(&a, &["config", "--get", "remote.origin.url"]);
    open_git_page(&shell, cx, "git-settings-address");

    // O `…@` esconde a senha, que não vai para o repositório.
    for refused in ["http://exemplo.org/n.git", "https://…@exemplo.org/n.git"] {
        click(cx, "git-settings-address");
        retype(cx, refused);
        click(cx, "git-address-save");
        assert!(asking(cx), "{refused}");
        assert!(shown(cx, "git-address-refused"));
        assert!(!shown(cx, "git-warning-action"));
        click(cx, "git-later");
    }

    assert_eq!(run(&a, &["config", "--get", "remote.origin.url"]), url);
    assert_eq!(head(&a), before);
    assert_eq!(head(&server(rig.root.path())), remote);
}

#[gpui_kit::test]
fn another_interval_is_picked_from_the_list(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let key = vault_key(&rig.root.path().join("a")).unwrap();
    open_git_page(&shell, cx, "git-settings-auto");
    click(cx, "git-settings-auto");

    click(cx, "git-settings-every");
    keys(cx, "down down down enter");

    assert_eq!(choices(cx)["auto"][&key], json!(30));
}

#[gpui_kit::test]
fn a_vault_without_a_repository_offers_to_create_one(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let elsewhere = testing::vault(&[("c.md", "c\n")]);
    open_folder(&shell, cx, elsewhere.path());
    open_git_page(&shell, cx, "git-settings-create");

    click(cx, "git-settings-create");

    assert!(elsewhere.path().join(".git").is_dir());
    assert!(!shown(cx, "git-settings-create"));
}

#[gpui_kit::test]
fn a_vault_set_to_receive_does_so_when_opened(cx: &mut TestAppContext) {
    let rig = rig(cx, &[("a.md", "um\n")]);
    let (shell, cx) = (rig.shell, rig.cx);
    let vault = rig.root.path().join("a");
    open_git_page(&shell, cx, "git-settings-open");
    click(cx, "git-settings-open");
    let elsewhere = testing::vault(&[("c.md", "c\n")]);
    open_folder(&shell, cx, elsewhere.path());
    write(&other(rig.root.path()).root, "a.md", "de lá\n");
    send(&other(rig.root.path()));
    write(&vault, "meu.md", "daqui\n");

    open_folder(&shell, cx, &vault);

    assert_eq!(fs::read_to_string(vault.join("a.md")).unwrap(), "de lá\n");
    // E o que mudou aqui vai junto, como a ajuda da opção diz.
    let a = git_testing::isolated(&vault, rig.root.path());
    assert_eq!(head(&server(rig.root.path())), head(&a));
}
