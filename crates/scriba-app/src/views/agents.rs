//! O plugin Agentes de IA: a linha "Acesso de agentes" do cartão "Vault aberto",
//! que diz o que o servidor MCP pode fazer no vault.

use std::path::{Path, PathBuf};

use gpui_kit::App;
use gpui_kit::assets::IconName;

use crate::app;
use crate::i18n::t;
use crate::plugins::{About, Brings, Group, Plugin, Profile, Registrar, With};
use crate::settings::AgentAccess;
use crate::settings_page::model::Row;
use crate::settings_page::registry::register_vault_row;
use crate::theme::metrics::TEXT_SMALL;
use crate::workspace::chrome::segmented_sized;

const CHOICES: [(&str, &str, AgentAccess); 3] = [
    ("off", "settings.agent_access.off", AgentAccess::Off),
    ("read", "settings.agent_access.read", AgentAccess::Read),
    ("write", "settings.agent_access.write", AgentAccess::Write),
];

pub const PLUGIN: Plugin = Plugin {
    id: "agents",
    profile: Profile::Full,
    locales: crate::LOCALES,
    register,
    about: Some(About {
        icon: IconName::Bot,
        group: Group::Outside,
        order: 2,
        brings: &[
            Brings {
                icon: IconName::Terminal,
                key: "plugin.agents.server",
                command: None,
            },
            Brings {
                icon: IconName::Folder,
                key: "plugin.agents.access",
                command: None,
            },
        ],
        with: &[
            With {
                id: "tasks",
                key: "plugin.agents.with.tasks",
            },
            With {
                id: "daily",
                key: "plugin.agents.with.daily",
            },
        ],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};

/// Inscreve a linha no cartão do vault aberto.
fn register(cx: &mut Registrar) {
    register_vault_row(cx, access_row);
}

/// Grava a escolha (`off`, `read` ou `write`) para o vault; outro valor é ignorado.
pub fn choose_access(vault: &Path, value: &str, cx: &mut App) {
    if let Some((_, _, access)) = CHOICES.iter().find(|(name, _, _)| *name == value) {
        app::update_settings(cx, |settings| settings.set_access(vault, *access));
    }
}

/// Desligado, leitura ou leitura e escrita, num segmentado.
fn access_row(root: PathBuf) -> Row {
    Row::option(
        "settings.agent_access",
        Some("settings.agent_access.help"),
        move |_, cx| {
            let access = app::settings(cx).access_for(&root);
            let items = CHOICES
                .iter()
                .map(|(value, key, _)| (format!("settings-agent-{value}"), t(key)))
                .collect();
            let chosen = CHOICES.iter().position(|(_, _, choice)| *choice == access);
            let vault = root.clone();
            let pick = move |index: usize, _: &mut gpui_kit::Window, cx: &mut App| {
                choose_access(&vault, CHOICES[index].0, cx)
            };
            segmented_sized(
                "settings-agent-access",
                items,
                chosen,
                pick,
                (24., TEXT_SMALL),
                cx,
            )
        },
    )
}
