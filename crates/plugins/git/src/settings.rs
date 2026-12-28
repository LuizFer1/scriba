//! A página "Git" das configurações: o que vale para o vault aberto.

use gpui_kit::assets::IconName;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::button::Button;
use gpui_kit::*;
use scriba_shell::app::zoomed;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::Registrar;
use scriba_shell::settings_page::Vault;
use scriba_shell::settings_page::model::{Page, Row, Section};
use scriba_shell::settings_page::parts;
use scriba_shell::settings_page::registry::{Group, SettingsPage, register_settings_page};
use scriba_shell::theme::metrics::TEXT_SMALL;

use crate::choices::Choices;
use crate::service::create;
use crate::{Identity, Repository, authorize, forms, service};

/// Os intervalos oferecidos, em minutos.
const INTERVALS: [u32; 4] = [5, 15, 30, 60];
const DEFAULT_INTERVAL: u32 = 15;
const INTERVAL_WIDTH: f32 = 150.;
const ADDRESS: &str = "git-settings-address";
const ADDRESS_WIDTH: f32 = 260.;

pub(crate) fn register(cx: &mut Registrar) {
    register_settings_page(
        cx,
        SettingsPage {
            group: Group::Vault,
            order: 40,
            build: page,
            takes_vault_sections: false,
        },
    );
}

fn page(_: &Vault, cx: &App) -> Page {
    let sections = match rows(cx) {
        rows if rows.is_empty() => Vec::new(),
        rows => vec![Section::card("git.settings.vault", rows)],
    };
    Page::new("plugin.git.title", IconName::GitBranch, sections)
        .lead(|_, cx| parts::caption(t("git.settings.scope"), cx))
}

/// Nenhuma sem um vault que o Git possa guardar.
fn rows(cx: &App) -> Vec<Row> {
    let Some(service) = service::existing(cx) else {
        return Vec::new();
    };
    let service = service.read(cx);
    let Some(vault) = service.vault() else {
        return Vec::new();
    };
    let choices = Choices::read(cx);
    match service.repository() {
        Repository::Missing => vec![create_row()],
        _ if !choices.authorized(vault) => vec![use_row()],
        repository => {
            let mut rows = Vec::new();
            // Só o que já foi lido: desenhar a página não chama o `git`.
            if let Repository::Ready(status) = repository {
                let busy = service.is_syncing();
                rows.push(signer_row(service.identity().cloned(), busy));
                rows.push(address_row(status.remote.clone(), busy));
            }
            let every = choices.interval(vault).map(|every| every.as_secs() / 60);
            rows.push(auto_row(every.is_some()));
            rows.extend(every.map(|minutes| interval_row(minutes.to_string())));
            rows.push(open_row(choices.receives_on_open(vault)));
            rows.push(leave_row());
            rows
        }
    }
}

fn control(id: &'static str, label: SharedString, cx: &App) -> Button {
    parts::button(id, label, None, true, cx).debug_selector(move || id.to_owned())
}

fn create_row() -> Row {
    Row::option("git.create", Some("git.missing"), |_, cx| {
        control("git-settings-create", t("git.create"), cx).on_click(|_, _, cx| create(cx))
    })
}

fn use_row() -> Row {
    Row::option("git.use", Some("git.unauthorized"), |_, cx| {
        control("git-settings-use", t("git.use"), cx).on_click(|_, _, cx| authorize(true, cx))
    })
}

fn signer_row(identity: Option<Identity>, busy: bool) -> Row {
    let help = Some("git.settings.signer.help");
    Row::option("git.settings.signer", help, move |_, cx| {
        let label = match &identity {
            Some(Identity { name, email }) => tf(
                "git.settings.signer.value",
                &[("name", name), ("email", email)],
            ),
            None => t("git.settings.define"),
        };
        control("git-settings-signer", label, cx)
            .disabled(busy)
            .on_click(move |_, window, cx| forms::edit_signer(identity.clone(), window, cx))
    })
}

fn address_row(address: Option<String>, busy: bool) -> Row {
    let help = Some("git.settings.address.help");
    Row::option("git.settings.address", help, move |_, cx| {
        // O rótulo do botão não trunca nem muda de tamanho: o endereço vai à parte.
        let button = match &address {
            Some(address) => parts::button_box(ADDRESS, true, cx)
                .debug_selector(|| ADDRESS.to_owned())
                .accessibility_label(address.clone())
                .child(
                    parts::mono(address.clone(), TEXT_SMALL, cx)
                        .max_w(zoomed(cx, ADDRESS_WIDTH))
                        .truncate(),
                ),
            None => control(ADDRESS, t("git.give_address"), cx),
        };
        button
            .disabled(busy)
            .on_click(move |_, window, cx| forms::edit_address(address.clone(), window, cx))
    })
}

fn switch_row(
    id: &'static str,
    (title, help): (&'static str, &'static str),
    on: bool,
    set: fn(bool, &mut App),
) -> Row {
    Row::option(title, Some(help), move |_, cx| {
        parts::toggle(id, on, move |on, _, cx| set(on, cx), cx)
            .debug_selector(move || id.to_owned())
    })
}

fn auto_row(on: bool) -> Row {
    let texts = ("git.settings.auto", "git.settings.auto.help");
    switch_row("git-settings-auto", texts, on, |on, cx| {
        service::choose(cx, |choices, vault| {
            choices.set_interval(vault, on.then_some(DEFAULT_INTERVAL));
        });
    })
}

fn open_row(on: bool) -> Row {
    let texts = ("git.settings.open", "git.settings.open.help");
    switch_row("git-settings-open", texts, on, |on, cx| {
        service::choose(cx, |choices, vault| choices.set_receives_on_open(vault, on));
    })
}

fn interval_row(current: String) -> Row {
    Row::option("git.settings.every", None, move |_, cx| {
        let choices = INTERVALS.map(|minutes| {
            let minutes = minutes.to_string();
            let label = tf("git.settings.minutes", &[("count", &minutes)]);
            (minutes.into(), label)
        });
        let select = parts::select(
            "git-settings-every",
            INTERVAL_WIDTH,
            choices.into(),
            current.into(),
            |minutes, cx| {
                let minutes = minutes.parse().ok();
                service::choose(cx, |choices, vault| choices.set_interval(vault, minutes));
            },
            cx,
        );
        div()
            .debug_selector(|| "git-settings-every".to_owned())
            .child(select)
    })
}

fn leave_row() -> Row {
    let help = Some("git.settings.leave.help");
    Row::option("git.settings.leave", help, |_, cx| {
        control("git-settings-leave", t("git.settings.leave.button"), cx)
            .on_click(|_, _, cx| authorize(false, cx))
    })
}
