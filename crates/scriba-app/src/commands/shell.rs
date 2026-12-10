//! Os comandos da janela principal e seus atalhos.

use std::rc::Rc;

use gpui_kit::*;

use super::{Command, CommandRegistry, Keymap};
use crate::app;
use crate::settings::ThemeChoice;
use crate::workspace::Workspace;
use crate::workspace::note_view::NoteMode;

/// Contexto de teclado da janela principal.
pub const KEY_CONTEXT: &str = "Scriba";

/// A única ação do GPUI para comandos: leva o id do registro.
#[derive(Clone, PartialEq, Default, Debug, gpui_kit::Action)]
#[action(namespace = scriba, no_json)]
pub struct RunCommand {
    pub id: SharedString,
}

pub type Handler = fn(&mut Workspace, &mut Window, &mut Context<Workspace>);

#[derive(Default)]
pub struct Commands {
    pub registry: CommandRegistry<Handler>,
    /// Atalhos efetivos, depois do que o usuário configurou.
    pub keymap: Keymap,
}

impl Global for Commands {}

fn command(
    id: &'static str,
    title_key: &'static str,
    default_keys: &'static [&'static str],
    run: Handler,
) -> Command<Handler> {
    Command {
        id,
        title_key,
        default_keys,
        run,
    }
}

fn all() -> Vec<Command<Handler>> {
    vec![
        command("note.new", "cmd.note_new", &["ctrl-n"], |w, window, cx| {
            w.prompt_new_note(None, window, cx)
        }),
        command("folder.new", "cmd.folder_new", &[], |w, window, cx| {
            w.prompt_new_folder(None, window, cx)
        }),
        command(
            "vault.open",
            "cmd.vault_open",
            &["ctrl-shift-o"],
            |w, window, cx| w.pick_vault(window, cx),
        ),
        command("vault.close", "cmd.vault_close", &[], |w, window, cx| {
            w.close_vault(window, cx)
        }),
        command(
            "note.quick_open",
            "cmd.quick_open",
            &["ctrl-o"],
            |w, window, cx| w.open_quick_open(window, cx),
        ),
        command(
            "tab.close",
            "cmd.tab_close",
            &["ctrl-w"],
            |w, window, cx| w.close_active_tab(window, cx),
        ),
        command(
            "tab.next",
            "cmd.tab_next",
            &["ctrl-tab"],
            |w, window, cx| w.cycle_tabs(true, window, cx),
        ),
        command(
            "tab.previous",
            "cmd.tab_previous",
            &["ctrl-shift-tab"],
            |w, window, cx| w.cycle_tabs(false, window, cx),
        ),
        command(
            "tab.split",
            "cmd.tab_split",
            &["ctrl-\\"],
            |w, window, cx| w.split_right(window, cx),
        ),
        command(
            "file.save",
            "cmd.file_save",
            &["ctrl-s"],
            |w, window, cx| w.save_active(window, cx),
        ),
        command(
            "view.toggle_sidebar",
            "cmd.toggle_sidebar",
            &["ctrl-b"],
            |w, _, cx| w.toggle_sidebar(cx),
        ),
        command(
            "view.toggle_right_sidebar",
            "cmd.toggle_right_sidebar",
            &["ctrl-alt-b"],
            |w, _, cx| w.toggle_right_sidebar(cx),
        ),
        command("view.theme_toggle", "cmd.theme_toggle", &[], |_, _, cx| {
            use gpui_kit::component::ActiveTheme as _;
            let choice = if cx.theme().mode.is_dark() {
                ThemeChoice::Light
            } else {
                ThemeChoice::Dark
            };
            set_theme(choice, cx);
        }),
        command("view.theme_light", "cmd.theme_light", &[], |_, _, cx| {
            set_theme(ThemeChoice::Light, cx)
        }),
        command("view.theme_dark", "cmd.theme_dark", &[], |_, _, cx| {
            set_theme(ThemeChoice::Dark, cx)
        }),
        command("view.theme_system", "cmd.theme_system", &[], |_, _, cx| {
            set_theme(ThemeChoice::System, cx)
        }),
        command(
            "editor.mode_cycle",
            "cmd.mode_cycle",
            &["ctrl-e"],
            |w, window, cx| w.cycle_mode(window, cx),
        ),
        command("editor.mode_live", "cmd.mode_live", &[], |w, window, cx| {
            w.set_mode(NoteMode::Live, window, cx)
        }),
        command(
            "editor.mode_source",
            "cmd.mode_source",
            &[],
            |w, window, cx| w.set_mode(NoteMode::Source, window, cx),
        ),
        command(
            "editor.mode_reading",
            "cmd.mode_reading",
            &[],
            |w, window, cx| w.set_mode(NoteMode::Reading, window, cx),
        ),
        command(
            "palette.open",
            "cmd.palette",
            &["ctrl-p", "ctrl-shift-p"],
            |w, window, cx| w.open_palette(window, cx),
        ),
        command(
            "settings.open",
            "cmd.settings",
            &["ctrl-,"],
            |w, window, cx| w.open_view("settings", window, cx),
        ),
        command(
            "note.rename",
            "cmd.note_rename",
            &["f2"],
            |w, window, cx| w.rename_active(window, cx),
        ),
        command("note.delete", "cmd.note_delete", &[], |w, window, cx| {
            w.delete_active(window, cx)
        }),
        command("note.reveal", "cmd.note_reveal", &[], |w, _, cx| {
            w.reveal_active(cx)
        }),
        command("app.quit", "cmd.quit", &["ctrl-q"], |w, window, cx| {
            w.quit(window, cx)
        }),
    ]
}

fn set_theme(choice: ThemeChoice, cx: &mut Context<Workspace>) {
    app::update_settings(cx, |settings| settings.appearance.theme = choice);
}

/// Registra os comandos e liga os atalhos.
pub fn init(cx: &mut App) {
    let mut registry = CommandRegistry::default();
    for command in all() {
        registry.register(command);
    }
    let keymap = registry.keymap(&app::settings(cx).keybindings);
    for (command, keys) in &keymap.rejected {
        eprintln!("scriba: atalho ignorado: {command} = \"{keys}\"");
    }
    let predicate = KeyBindingContextPredicate::parse(KEY_CONTEXT)
        .ok()
        .map(Rc::new);
    let bindings: Vec<KeyBinding> = keymap
        .bindings
        .iter()
        .filter_map(|binding| {
            let action = RunCommand {
                id: binding.command.into(),
            };
            KeyBinding::load(
                &binding.keys,
                Box::new(action),
                predicate.clone(),
                false,
                None,
                cx,
            )
            .ok()
        })
        .collect();
    cx.bind_keys(bindings);
    cx.set_global(Commands { registry, keymap });
}

/// Executa um comando pelo id.
pub fn run(workspace: &mut Workspace, id: &str, window: &mut Window, cx: &mut Context<Workspace>) {
    let handler = cx.global::<Commands>().registry.get(id).map(|c| c.run);
    if let Some(handler) = handler {
        handler(workspace, window, cx);
    }
}
