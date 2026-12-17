//! A seção "Arquivos .md": como tornar o Scriba o app padrão. Nada aqui grava
//! no registro: escolher o padrão é ato do usuário.

#[cfg(windows)]
use std::path::Path;

use gpui_kit::component::button::Button;
use gpui_kit::component::setting::SettingItem;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{ParentElement as _, Styled as _, div, px};

use super::search::keywords;
use crate::i18n::t;
use crate::theme::metrics::{SETTINGS_COLUMN, TextCaption as _};

/// Cópia instalada: o exe está em `%LocalAppData%\Programs\Scriba\scriba.exe`,
/// sem diferenciar maiúsculas. O zip portátil roda de qualquer outra pasta.
#[cfg(windows)]
pub(super) fn is_installed(exe: &Path, local_app_data: &Path) -> bool {
    let installed = local_app_data
        .join("Programs")
        .join("Scriba")
        .join("scriba.exe");
    let parts = |path: &Path| {
        path.components()
            .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
            .collect::<Vec<_>>()
    };
    parts(exe) == parts(&installed)
}

#[cfg(windows)]
fn installed_copy() -> bool {
    let exe = std::env::current_exe();
    let base = std::env::var_os("LOCALAPPDATA");
    matches!((exe, base), (Ok(exe), Some(base)) if is_installed(&exe, Path::new(&base)))
}

/// A chave do texto para esta plataforma e se há o botão de configurações.
fn help_key() -> (&'static str, bool) {
    #[cfg(windows)]
    return if installed_copy() {
        ("settings.md_files.installed", true)
    } else {
        ("settings.md_files.portable", false)
    };
    #[cfg(not(windows))]
    ("settings.md_files.linux", false)
}

pub(super) fn md_files_item() -> SettingItem {
    let (key, button) = help_key();
    SettingItem::render(move |_, _, cx| {
        div()
            .v_flex()
            .gap_2()
            .w_full()
            .max_w(px(SETTINGS_COLUMN))
            .child(div().font_semibold().child(t("settings.md_files")))
            .child(
                div()
                    .text_caption()
                    .text_color(cx.theme().muted_foreground)
                    .child(t(key)),
            )
            .when(button, |this| {
                this.child(
                    Button::new("md-files-default-apps")
                        .outline()
                        .small()
                        .label(t("settings.md_files.open_settings"))
                        .on_click(|_, _, cx| cx.open_url("ms-settings:defaultapps")),
                )
            })
    })
    .keywords(keywords("settings.md_files", Some(key)))
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn only_the_per_user_install_folder_counts_as_installed() {
        let base = Path::new(r"C:\Users\ana\AppData\Local");
        let at = |path: &str| is_installed(Path::new(path), base);
        assert!(at(r"C:\Users\ana\AppData\Local\Programs\Scriba\scriba.exe"));
        assert!(at(r"c:\users\ANA\appdata\local\programs\scriba\SCRIBA.EXE"));
        assert!(at("C:/Users/ana/AppData/Local/Programs/Scriba/scriba.exe"));
        assert!(!at(r"D:\Portatil\Scriba\scriba.exe"));
        assert!(!at(r"C:\Users\ana\AppData\Local\Programs\Outro\scriba.exe"));
    }
}
