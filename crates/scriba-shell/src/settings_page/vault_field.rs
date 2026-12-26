//! Um campo de texto para uma opção do vault, com o "⋯" que escolhe uma pasta
//! ou uma nota nele.

use gpui_kit::assets::IconName;
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::model::Row;
use super::{Vault, parts};
use crate::app::zoomed;
use crate::i18n::t;
use crate::theme::metrics::{
    RADIUS_MD, SETTINGS_CONTROL, SETTINGS_FIELD, SPACE_2, SPACE_2P5, TEXT_BODY, TEXT_SMALL,
};
use crate::workspace::chrome::icon_button;
use crate::workspace::store::VaultConfig;

pub type Get = fn(&VaultConfig) -> &str;
pub type Set = fn(&mut VaultConfig, String);

/// O que o botão "⋯" do campo oferece.
#[derive(Clone, Copy)]
pub enum Pick {
    Folder,
    /// Uma nota da pasta de modelos, sem o `.md`.
    Template,
    /// Campo de formato, sem botão.
    None,
}

/// O campo de 300 px de uma opção, com o ícone e o "⋯" que escolhe no vault.
pub fn field(
    key: &'static str,
    vault: &Vault,
    (get, set): (Get, Set),
    pick: Pick,
    placeholder: Option<&'static str>,
    window: &mut Window,
    cx: &mut App,
) -> AnyElement {
    let store = vault.store().clone();
    let value: SharedString = get(store.read(cx).config()).to_owned().into();
    let write = store.clone();
    let state = parts::text_state(
        key,
        value,
        placeholder.map(t).unwrap_or_default(),
        move |value, cx| {
            write.update(cx, |store, cx| {
                store.update_config(|config| set(config, value.to_string()), cx);
            });
        },
        window,
        cx,
    );
    let theme = cx.theme();
    let icon = match pick {
        Pick::Folder => Some(IconName::Folder),
        Pick::Template => Some(IconName::FileText),
        Pick::None => None,
    };
    let input = Styled::h(Input::new(&state), zoomed(cx, SETTINGS_CONTROL))
        .w(zoomed(cx, SETTINGS_FIELD))
        .px(zoomed(cx, SPACE_2P5))
        .gap(zoomed(cx, SPACE_2))
        .rounded(px(RADIUS_MD))
        .bg(theme.popover)
        .map(|this| match icon {
            Some(icon) => this.text_size(zoomed(cx, TEXT_BODY)).prefix(
                Icon::new(icon)
                    .size(zoomed(cx, 15.))
                    .text_color(theme.muted_foreground),
            ),
            None => this
                .font_family(theme.mono_font_family.clone())
                .text_size(zoomed(cx, TEXT_SMALL)),
        });
    match pick {
        Pick::None => input.into_any_element(),
        _ => input
            .suffix(chooser(key, vault, set, pick, cx))
            .into_any_element(),
    }
}

/// O "⋯": a lista das pastas do vault, ou das notas da pasta de modelos.
fn chooser(key: &'static str, vault: &Vault, set: Set, pick: Pick, cx: &App) -> impl IntoElement {
    use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
    let config = vault.store().read(cx).config();
    let choices: Vec<(String, SharedString)> = match pick {
        Pick::Template => {
            let folder = folder_prefix(&config.templates_folder);
            vault
                .model()
                .read(cx)
                .notes()
                .into_iter()
                .filter(|path| is_inside(path, &folder))
                .map(|path| {
                    let value = path.as_str().trim_end_matches(".md").to_owned();
                    (value.clone(), value.into())
                })
                .collect()
        }
        _ => std::iter::once((String::new(), t("settings.vault.root")))
            .chain(
                vault
                    .model()
                    .read(cx)
                    .folders()
                    .into_iter()
                    .map(|folder: VaultPath| {
                        (
                            folder.as_str().to_owned(),
                            folder.as_str().to_owned().into(),
                        )
                    }),
            )
            .collect(),
    };
    let store = vault.store().clone();
    icon_button(
        SharedString::from(format!("{key}-pick")),
        IconName::Ellipsis,
        22.,
        14.,
        false,
        cx,
    )
    .tooltip(t("settings.vault.pick"))
    .dropdown_menu(move |menu, _, _| {
        let menu = choices.iter().fold(menu, |menu, (value, label)| {
            let (value, store) = (value.clone(), store.clone());
            menu.item(PopupMenuItem::new(label.clone()).on_click(move |_, _, cx| {
                let value = value.clone();
                store.update(cx, |store, cx| {
                    store.update_config(|config| set(config, value), cx)
                });
            }))
        });
        menu.scrollable(true)
    })
}

pub fn field_row(
    key: &'static str,
    help: &'static str,
    vault: &Vault,
    access: (Get, Set),
    pick: Pick,
    placeholder: Option<&'static str>,
) -> Row {
    let vault = vault.clone();
    Row::option(key, Some(help), move |window, cx| {
        field(key, &vault, access, pick, placeholder, window, cx)
    })
}

/// A pasta como o usuário a digitou, pronta para [`is_inside`]; vazia é a raiz.
pub fn folder_prefix(typed: &str) -> String {
    let folder = typed.trim().replace('\\', "/").to_lowercase();
    match folder.trim_matches('/') {
        "" => String::new(),
        folder => format!("{folder}/"),
    }
}

pub fn is_inside(note: &VaultPath, prefix: &str) -> bool {
    note.as_str().to_lowercase().starts_with(prefix)
}

#[cfg(test)]
mod tests {
    use scriba_core::vault::VaultPath;

    use super::{folder_prefix, is_inside};

    #[test]
    fn the_templates_folder_accepts_what_the_user_typed() {
        let note = VaultPath::new("Templates/Diário.md").expect("caminho válido");
        for typed in ["Templates", " templates/ ", "Templates\\", "/TEMPLATES"] {
            assert!(is_inside(&note, &folder_prefix(typed)), "{typed}");
        }
        assert!(!is_inside(&note, &folder_prefix("Temp")));
        // Sem pasta, o seletor mostra o vault inteiro.
        assert!(is_inside(&note, &folder_prefix(" ")));
    }
}
