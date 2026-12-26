//! O `Host` do servidor MCP (`scriba mcp`): lê as configurações do app e fala com a janela aberta.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use scriba_core::cache::Cache;
use scriba_core::vault::VaultPath;
use scriba_mcp::{Access, Host};

use crate::i18n::tf;
use crate::settings::{AgentAccess, Settings, config_dir, local_dir};
use crate::single_instance::{Action, External, Request, send_if_running};
use crate::views::agents;

pub struct AppHost;

impl AppHost {
    /// Entrega o pedido à janela aberta; `false` se o app está fechado.
    fn send(request: &Request) -> Result<bool, String> {
        send_if_running(&config_dir(), request).map_err(|error| error.to_string())
    }

    /// Com o app fechado, abre a nota numa instância nova (a linha só vale com o app aberto).
    fn launch(vault: &Path, note: &VaultPath) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|error| error.to_string())?;
        Command::new(exe)
            .arg("open")
            .arg(note.as_str())
            .arg("--vault")
            .arg(vault)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(drop)
            .map_err(|error| error.to_string())
    }
}

impl Host for AppHost {
    fn known_vaults(&self) -> Vec<PathBuf> {
        Settings::read(&config_dir()).recent_vaults
    }

    fn access(&self, vault: &Path) -> Access {
        let settings = Settings::read(&config_dir());
        // Desligado com o servidor no ar, todo vault fica sem acesso.
        if !settings.chosen(agents::PLUGIN.id) {
            return Access::Off;
        }
        match settings.access_for(vault) {
            AgentAccess::Off => Access::Off,
            AgentAccess::Read => Access::Read,
            AgentAccess::Write => Access::Write,
        }
    }

    fn plugin_on(&self, id: &str) -> bool {
        // Só perguntam por Agentes, Tarefas e Diárias, que não precisam de
        // outro: a escolha basta.
        Settings::read(&config_dir()).chosen(id)
    }

    fn index_cache(&self, vault: &Path) -> Option<PathBuf> {
        Some(Cache::file_for(&local_dir().join("index"), vault)).filter(|file| file.exists())
    }

    fn changed(&self, _vault: &Path, paths: &[PathBuf]) {
        // Sem janela aberta não há o que avisar; a próxima abertura relê o disco.
        let _ = Self::send(&Request::Changed(paths.to_vec()));
    }

    fn trash(&self, path: &Path) -> Result<(), String> {
        trash::delete(path).map_err(|error| error.to_string())
    }

    fn open(&self, vault: &Path, note: &VaultPath, line: Option<u32>) -> Result<(), String> {
        let action = Action::Open {
            target: note.as_str().to_owned(),
            create: false,
            line,
        };
        let request = Request::Run(External {
            vault: vault.to_owned(),
            action,
            from_link: false,
        });
        let opened = match Self::send(&request) {
            Ok(true) => Ok(()),
            Ok(false) => Self::launch(vault, note),
            Err(error) => Err(error),
        };
        opened.map_err(|error| tf("mcp.error.open_failed", &[("error", &error)]).to_string())
    }

    fn message(&self, key: &str, args: &[(&str, &str)]) -> String {
        tf(key, args).to_string()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_mcp_message_key_exists_in_both_locales() {
        crate::i18n::add(crate::LOCALES);
        for lang in crate::i18n::Lang::ALL {
            for key in scriba_mcp::MESSAGE_KEYS {
                assert_ne!(
                    crate::i18n::t_in(lang, key).as_ref(),
                    *key,
                    "{key} em {lang:?}"
                );
            }
        }
    }
}
