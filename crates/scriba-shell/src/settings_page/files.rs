//! A página "Arquivos": salvar, o que fica em segundo plano e o vault aberto,
//! com o resumo do vault e das teclas à direita.

use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::{ActiveTheme as _, StyledExt as _};
use gpui_kit::*;

use super::md_files::md_files_row;
use super::model::{Page, Row, Section, keywords};
use super::{Vault, parts, registry};
use crate::app::{self, zoomed};
use crate::commands::display_keys;
use crate::commands::shell::{Commands, RunCommand};
use crate::i18n::{t, tn};
use crate::settings::Settings;
use crate::theme::metrics::{SETTINGS_ASIDE_TOP, SPACE_2, TEXT_SMALL};
use crate::workspace::store::VaultStore;

/// O arquivo das opções por vault, relativo ao vault.
pub const VAULT_CONFIG: &str = ".scriba/config.json";

fn switch_row(
    key: &'static str,
    help: &'static str,
    get: fn(&Settings) -> bool,
    set: fn(&mut Settings, bool),
) -> Row {
    Row::option(key, Some(help), move |_, cx| {
        let on = get(app::settings(cx));
        parts::toggle(
            key,
            on,
            move |value, _, cx| app::update_settings(cx, |s| set(s, value)),
            cx,
        )
    })
}

/// O vault aberto que grava `.scriba/`; o avulso e a janela vazia não contam.
fn open_vault(store: &Entity<VaultStore>, cx: &App) -> Option<PathBuf> {
    let store = store.read(cx);
    store
        .root()
        .filter(|_| store.is_persisted())
        .map(Path::to_owned)
}

pub(super) fn page(vault: &Vault, cx: &App) -> Page {
    let open = open_vault(&vault.store, cx);
    let mut sections = vec![
        Section::card(
            "settings.group.save",
            vec![switch_row(
                "settings.autosave",
                "settings.autosave.help",
                |s| s.autosave,
                |s, v| s.autosave = v,
            )],
        ),
        Section::card(
            "settings.group.background",
            vec![
                switch_row(
                    "settings.run_in_background",
                    "settings.run_in_background.help",
                    |s| s.run_in_background,
                    |s, v| s.run_in_background = v,
                ),
                switch_row(
                    "settings.start_with_system",
                    "settings.start_with_system.help",
                    |s| s.start_with_system,
                    |s, v| s.start_with_system = v,
                ),
            ],
        ),
    ];
    if let Some(root) = open.clone() {
        sections.push(Section::card(
            "settings.vault_open",
            std::iter::once(vault_row(root.clone(), vault))
                .chain(registry::vault_rows(cx).map(|row| row(root.clone())))
                .collect(),
        ));
    }
    sections.push(Section::card("settings.section.app", vec![md_files_row()]));
    let vault = vault.clone();
    Page::new("settings.files", IconName::Folder, sections)
        .aside(SETTINGS_ASIDE_TOP, move |_, cx| {
            aside(open.as_deref(), &vault, cx)
        })
}

/// Um comando dado pela linha de comandos, como pelo menu.
pub(super) fn run_command(command: &'static str, window: &mut Window, cx: &mut App) {
    let generation = cx.global::<Commands>().generation;
    let action = RunCommand {
        id: command.into(),
        generation,
    };
    window.dispatch_action(Box::new(action), cx);
}

fn name_of(root: &Path) -> String {
    root.file_name().map_or_else(
        || root.display().to_string(),
        |name| name.to_string_lossy().into_owned(),
    )
}

fn note_count(vault: &Vault, cx: &App) -> usize {
    vault
        .index
        .read(cx)
        .data()
        .files()
        .filter(|path| path.is_note())
        .count()
}

/// O vault: nome, caminho e notas, com "Mostrar na pasta" e "Trocar de vault".
fn vault_row(root: PathBuf, vault: &Vault) -> Row {
    let vault = vault.clone();
    Row::new(
        keywords("settings.vault_open", Some("settings.vault.switch")),
        move |_, cx| {
            let count = note_count(&vault, cx);
            let muted = cx.theme().muted_foreground;
            let reveal = root.clone();
            let help = parts::help(
                div()
                    .h_flex()
                    .min_w_0()
                    .child(
                        parts::mono(root.display().to_string(), TEXT_SMALL, cx)
                            .min_w_0()
                            .truncate(),
                    )
                    .child(
                        div()
                            .flex_none()
                            .child(format!(" · {}", tn("settings.vault_notes", count))),
                    ),
                cx,
            )
            .text_color(muted);
            let reveal = parts::button(
                "settings-vault-reveal",
                t("settings.vault.reveal"),
                Some(IconName::ExternalLink),
                true,
                cx,
            )
            .on_click(move |_, _, cx| cx.reveal_path(&reveal));
            let switch = parts::button(
                "settings-vault-switch",
                t("settings.vault.switch"),
                None,
                true,
                cx,
            )
            .on_click(|_, window, cx| run_command("vault.close", window, cx));
            let buttons = div()
                .h_flex()
                .flex_wrap()
                .justify_end()
                .gap(zoomed(cx, SPACE_2))
                .child(
                    div()
                        .debug_selector(|| "vault-reveal".to_owned())
                        .child(reveal),
                )
                .child(
                    div()
                        .debug_selector(|| "vault-switch".to_owned())
                        .child(switch),
                );
            parts::option_row(
                name_of(&root).into(),
                Some(help.into_any_element()),
                buttons.into_any_element(),
                cx,
            )
            // Na janela mínima, os botões descem para baixo do nome.
            .flex_wrap()
            .debug_selector(|| "vault-row".to_owned())
        },
    )
}

/// Os atalhos de um comando como `Ctrl+S`, ou nada se ele não tem.
pub(super) fn keys_of(command: &str, cx: &App) -> Option<String> {
    cx.global::<Commands>()
        .keymap
        .bindings
        .iter()
        .find(|binding| binding.command == command)
        .map(|binding| display_keys(&binding.keys))
}

fn aside(open: Option<&Path>, vault: &Vault, cx: &App) -> Div {
    let value = |text: String, mono: bool| match mono {
        true => parts::mono(text, TEXT_SMALL, cx)
            .min_w_0()
            .truncate()
            .into_any_element(),
        false => div().child(text).into_any_element(),
    };
    let key = |command: &str| match keys_of(command, cx) {
        Some(keys) => parts::chip(keys, cx).into_any_element(),
        None => value(t("settings.keyboard.none").to_string(), false),
    };
    div()
        .v_flex()
        .gap(zoomed(cx, SPACE_2))
        .child(parts::aside_title(t("settings.summary"), cx))
        .children(open.map(|root| {
            parts::summary(
                Some(t("settings.vault_open")),
                [
                    (
                        t("settings.vault.name").into_any_element(),
                        value(name_of(root), false),
                    ),
                    (
                        t("settings.vault.folder").into_any_element(),
                        value(root.display().to_string(), true),
                    ),
                    (
                        t("settings.vault.notes_label").into_any_element(),
                        value(note_count(vault, cx).to_string(), false),
                    ),
                    (
                        t("settings.vault.config").into_any_element(),
                        value(VAULT_CONFIG.to_owned(), true),
                    ),
                ],
                cx,
            )
        }))
        .child(parts::summary(
            Some(t("settings.keys")),
            [
                (t("settings.keys.save").into_any_element(), key("file.save")),
                (t("settings.keys.quit").into_any_element(), key("app.quit")),
            ],
            cx,
        ))
}

#[cfg(test)]
mod tests {
    use gpui_kit::AppContext as _;

    use super::open_vault;
    use crate::workspace::store::VaultStore;

    #[gpui_kit::test]
    fn only_a_persisted_open_vault_has_the_row(cx: &mut gpui_kit::TestAppContext) {
        let root = tempfile::tempdir().unwrap();
        let store = cx.new(|_| VaultStore::default());
        assert_eq!(cx.update(|cx| open_vault(&store, cx)), None);
        for persist in [false, true] {
            store.update(cx, |store, cx| store.open(root.path(), persist, cx));
            let found = cx.update(|cx| open_vault(&store, cx));
            assert_eq!(found.is_some(), persist);
        }
    }
}
