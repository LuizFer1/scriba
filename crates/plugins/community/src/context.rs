//! O que um plugin sabe do Scriba a cada chamada.

use std::collections::BTreeSet;

use gpui_kit::component;
use gpui_kit::{App, Hsla, Rgba};
use scriba_community::{API, Permission};
use scriba_core::vault::{ExcludedFolders, VaultPath};
use scriba_plugin_api::{Context, Theme};
use scriba_shell::i18n::language;
use scriba_shell::views::runtime::last_note;
use scriba_shell::workspace::store::VaultStore;

/// O contexto de uma chamada a um plugin com estas permissões. `note` é a nota
/// do bloco; sem ela, vale a que está em foco. As cores são as de `look`.
pub fn context(
    granted: &BTreeSet<Permission>,
    note: Option<&VaultPath>,
    store: &VaultStore,
    look: &component::Theme,
    cx: &App,
) -> Context {
    let mut context = Context::default();
    context.api = API.to_owned();
    context.language = language().code().to_owned();
    context.theme = theme(look);
    context.vault = store
        .root()
        .and_then(|root| Some(root.file_name()?.to_string_lossy().into_owned()));
    let reads = [Permission::ReadNotes, Permission::WriteNotes];
    if reads.iter().any(|permission| granted.contains(permission)) {
        let excluded = ExcludedFolders::new(&store.config().excluded_folders);
        context.note = note
            .cloned()
            .or_else(|| last_note(cx))
            .filter(|note| !excluded.contains(note))
            .map(|note| note.as_str().to_owned());
    }
    context
}

fn theme(ours: &component::Theme) -> Theme {
    let mut theme = Theme::default();
    theme.dark = ours.mode.is_dark();
    theme.background = hex(ours.background);
    theme.text = hex(ours.foreground);
    theme.muted = hex(ours.muted_foreground);
    theme.accent = hex(ours.primary);
    theme.border = hex(ours.border);
    theme
}

fn hex(color: Hsla) -> String {
    let color = Rgba::from(color);
    let [r, g, b] = [color.r, color.g, color.b].map(|channel| (channel * 255.).round() as u8);
    format!("#{r:02x}{g:02x}{b:02x}")
}
