//! Os comandos da janela principal e seus atalhos.

use std::rc::Rc;

use gpui_kit::*;

use super::{Command, CommandRegistry, Keymap, strokes};
use crate::app;
use crate::editor::{Format, MarkdownEditor};
use crate::settings::ThemeChoice;
use crate::update;
use crate::workspace::Workspace;
use crate::workspace::note_view::NoteMode;

/// Contexto de teclado da janela principal.
pub const KEY_CONTEXT: &str = "Scriba";
/// O texto da nota com o foco.
const TEXT_CONTEXT: &str = "Scriba > ScribaEditor";
/// A nota com o foco, incluindo os campos da busca nela.
const NOTE_CONTEXT: &str = "Scriba > ScribaMarkdown";
/// O contexto em que o editor liga os atalhos da busca dele.
const EDITOR_FIND_CONTEXT: &str = "ScribaMarkdown";

/// A única ação do GPUI para comandos: leva o id do registro.
#[derive(Clone, PartialEq, Default, Debug, gpui_kit::Action)]
#[action(namespace = scriba, no_json)]
pub struct RunCommand {
    pub id: SharedString,
    /// Qual montagem dos atalhos o ligou; ver [`rebind`].
    pub generation: u64,
}

pub type Handler = fn(&mut Workspace, &mut Window, &mut Context<Workspace>);

#[derive(Default)]
pub struct Commands {
    pub registry: CommandRegistry<Handler>,
    /// Atalhos efetivos, depois do que o usuário configurou.
    pub keymap: Keymap,
    /// Muda a cada [`rebind`]: os atalhos de montagens anteriores não valem.
    pub generation: u64,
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
            "nav.back",
            "cmd.nav_back",
            &["alt-left"],
            |w, window, cx| w.nav_back(window, cx),
        ),
        command(
            "nav.forward",
            "cmd.nav_forward",
            &["alt-right"],
            |w, window, cx| w.nav_forward(window, cx),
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
            &["ctrl-shift-enter"],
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
            &["ctrl-\\"],
            |w, _, cx| w.toggle_sidebar(cx),
        ),
        command(
            "view.toggle_right_sidebar",
            "cmd.toggle_right_sidebar",
            &["ctrl-shift-\\"],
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
        command("view.zoom_in", "cmd.zoom_in", &["ctrl-="], |_, _, cx| {
            zoom_by(0.1, cx)
        }),
        command("view.zoom_out", "cmd.zoom_out", &["ctrl--"], |_, _, cx| {
            zoom_by(-0.1, cx)
        }),
        command(
            "view.zoom_reset",
            "cmd.zoom_reset",
            &["ctrl-0"],
            |_, _, cx| {
                app::update_settings(cx, |settings| settings.appearance.zoom = 1.0);
            },
        ),
        command(
            "editor.mode_cycle",
            "cmd.mode_cycle",
            &["ctrl-shift-e"],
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
        command(
            "view.search",
            "cmd.search",
            &["ctrl-shift-f"],
            |w, window, cx| w.open_search(window, cx),
        ),
        command("view.tags", "cmd.tags", &[], |w, window, cx| {
            w.open_view("tags", window, cx)
        }),
        command("view.backlinks", "cmd.backlinks", &[], |w, window, cx| {
            w.open_view("backlinks", window, cx)
        }),
        command("view.outline", "cmd.outline", &[], |w, window, cx| {
            w.open_view("outline", window, cx)
        }),
        command(
            "note.daily",
            "cmd.daily",
            &["ctrl-shift-d"],
            |w, window, cx| w.open_daily_note(window, cx),
        ),
        command(
            "template.insert",
            "cmd.template_insert",
            &[],
            |w, window, cx| w.open_templates(window, cx),
        ),
        command("note.favorite", "cmd.favorite", &[], |w, _, cx| {
            w.toggle_active_favorite(cx)
        }),
        command("update.check", "cmd.update_check", &[], |w, window, cx| {
            w.check_for_updates(window, cx)
        }),
        // Sem versão baixada ainda, procura uma.
        command(
            "update.restart",
            "cmd.update_restart",
            &[],
            |w, window, cx| match update::status(cx) {
                update::Status::Ready(_) => w.restart_to_update(window, cx),
                _ => w.check_for_updates(window, cx),
            },
        ),
        command("app.quit", "cmd.quit", &["ctrl-q"], |w, window, cx| {
            w.quit(window, cx)
        }),
        command(
            "format.bold",
            "cmd.format_bold",
            &["ctrl-b"],
            |w, window, cx| w.format(Format::Bold, window, cx),
        ),
        command(
            "format.italic",
            "cmd.format_italic",
            &["ctrl-i"],
            |w, window, cx| w.format(Format::Italic, window, cx),
        ),
        command(
            "format.strikethrough",
            "cmd.format_strikethrough",
            &["ctrl-shift-x"],
            |w, window, cx| w.format(Format::Strikethrough, window, cx),
        ),
        command(
            "format.highlight",
            "cmd.format_highlight",
            &[],
            |w, window, cx| w.format(Format::Highlight, window, cx),
        ),
        command(
            "format.comment",
            "cmd.format_comment",
            &[],
            |w, window, cx| w.format(Format::Comment, window, cx),
        ),
        command(
            "format.code",
            "cmd.format_code",
            &["ctrl-e"],
            |w, window, cx| w.format(Format::Code, window, cx),
        ),
        command(
            "format.link",
            "cmd.format_link",
            &["ctrl-k"],
            |w, window, cx| w.format(Format::Link, window, cx),
        ),
        command(
            "format.heading1",
            "cmd.format_heading1",
            &["ctrl-shift-1"],
            |w, window, cx| w.format(Format::Heading(1), window, cx),
        ),
        command(
            "format.heading2",
            "cmd.format_heading2",
            &["ctrl-shift-2"],
            |w, window, cx| w.format(Format::Heading(2), window, cx),
        ),
        command(
            "format.heading3",
            "cmd.format_heading3",
            &["ctrl-shift-3"],
            |w, window, cx| w.format(Format::Heading(3), window, cx),
        ),
        command(
            "format.heading4",
            "cmd.format_heading4",
            &["ctrl-shift-4"],
            |w, window, cx| w.format(Format::Heading(4), window, cx),
        ),
        command(
            "format.heading5",
            "cmd.format_heading5",
            &["ctrl-shift-5"],
            |w, window, cx| w.format(Format::Heading(5), window, cx),
        ),
        command(
            "format.heading6",
            "cmd.format_heading6",
            &["ctrl-shift-6"],
            |w, window, cx| w.format(Format::Heading(6), window, cx),
        ),
        command("editor.find", "cmd.find", &["ctrl-f"], |w, window, cx| {
            w.open_find(false, window, cx)
        }),
        command(
            "editor.replace",
            "cmd.replace",
            &["ctrl-h"],
            |w, window, cx| w.open_find(true, window, cx),
        ),
        command(
            "editor.fold_all",
            "cmd.fold_all",
            &["ctrl-shift-["],
            |w, _, cx| w.fold_active(MarkdownEditor::fold_all, cx),
        ),
        command(
            "editor.unfold_all",
            "cmd.unfold_all",
            &["ctrl-shift-]"],
            |w, _, cx| w.fold_active(MarkdownEditor::unfold_all, cx),
        ),
        command(
            "properties.add",
            "cmd.properties_add",
            &["ctrl-;"],
            |w, window, cx| w.add_properties(window, cx),
        ),
        command("editor.fold_toggle", "cmd.fold_toggle", &[], |w, _, cx| {
            w.fold_active(MarkdownEditor::toggle_fold_at_cursor, cx)
        }),
        command(
            "format.heading_none",
            "cmd.format_heading_none",
            &["ctrl-shift-0"],
            |w, window, cx| w.format(Format::Heading(0), window, cx),
        ),
        command(
            "format.bullet_list",
            "cmd.format_bullet_list",
            &[],
            |w, window, cx| w.format(Format::BulletList, window, cx),
        ),
        command(
            "format.numbered_list",
            "cmd.format_numbered_list",
            &[],
            |w, window, cx| w.format(Format::NumberedList, window, cx),
        ),
        command(
            "format.task_list",
            "cmd.format_task_list",
            &[],
            |w, window, cx| w.format(Format::TaskList, window, cx),
        ),
        command("format.quote", "cmd.format_quote", &[], |w, window, cx| {
            w.format(Format::Quote, window, cx)
        }),
        command(
            "format.code_block",
            "cmd.format_code_block",
            &[],
            |w, window, cx| w.format(Format::CodeBlock, window, cx),
        ),
    ]
}

fn set_theme(choice: ThemeChoice, cx: &mut Context<Workspace>) {
    app::update_settings(cx, |settings| settings.appearance.theme = choice);
}

fn zoom_by(step: f32, cx: &mut Context<Workspace>) {
    app::update_settings(cx, |settings| settings.appearance.zoom += step);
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
    cx.set_global(Commands {
        registry,
        keymap,
        generation: 0,
    });
    // O editor liga os atalhos dele quando o primeiro é criado. Criar um agora
    // faz os nossos virem depois, e valerem mais no mesmo contexto.
    cx.new(|cx| MarkdownEditor::new("", cx));
    bind(cx);
}

/// Refaz os atalhos depois que o usuário os mudou, sem reiniciar. O GPUI não
/// tira um atalho sem tirar também os do GPUI Kit e do editor: os antigos desta
/// janela continuam no mapa, mas com uma geração vencida, e passam a tecla
/// adiante. (Um `NoAction` não serve: num contexto mais fundo ele calaria
/// também os atalhos novos dos contextos de cima.)
pub fn rebind(cx: &mut App) {
    let overrides = app::settings(cx).keybindings.clone();
    let commands = cx.global_mut::<Commands>();
    commands.keymap = commands.registry.keymap(&overrides);
    commands.generation += 1;
    bind(cx);
}

/// Onde o atalho do comando vale: os de formatação só com o foco no texto, os
/// de busca com o foco na nota.
fn context(command: &str) -> &'static str {
    match command {
        "editor.find" | "editor.replace" => NOTE_CONTEXT,
        _ if command.starts_with("format.") => TEXT_CONTEXT,
        _ => KEY_CONTEXT,
    }
}

fn predicate(context: &str) -> Option<Rc<KeyBindingContextPredicate>> {
    KeyBindingContextPredicate::parse(context).ok().map(Rc::new)
}

fn load(
    keys: &str,
    action: Box<dyn Action>,
    predicate: Option<Rc<KeyBindingContextPredicate>>,
    cx: &App,
) -> Option<KeyBinding> {
    KeyBinding::load(keys, action, predicate, false, None, cx).ok()
}

/// Anula os atalhos de busca que o editor liga por conta própria, para ela
/// obedecer ao registro como os outros comandos. Só a ação da busca é anulada.
fn unbind_editor_find(cx: &App) -> Vec<KeyBinding> {
    let Some(wanted) = predicate(EDITOR_FIND_CONTEXT) else {
        return Vec::new();
    };
    let wanted = wanted.to_string();
    let find: Vec<(&str, &'static str)> = ["ctrl-f", "ctrl-h"]
        .into_iter()
        .filter_map(|keys| {
            let stroke = strokes(keys)?;
            let keymap = cx.key_bindings();
            let keymap = keymap.borrow();
            let name = keymap.bindings().find_map(|binding| {
                let theirs = binding.match_keystrokes(&stroke) == Some(false)
                    && binding.predicate().is_some_and(|p| p.to_string() == wanted)
                    && !binding.action().as_any().is::<Unbind>();
                theirs.then(|| binding.action().name())
            })?;
            Some((keys, name))
        })
        .collect();
    find.into_iter()
        .filter_map(|(keys, name)| {
            let unbind = Box::new(Unbind(name.into()));
            load(keys, unbind, predicate(EDITOR_FIND_CONTEXT), cx)
        })
        .collect()
}

fn bind(cx: &mut App) {
    let mut bindings = unbind_editor_find(cx);
    let commands = cx.global::<Commands>();
    let generation = commands.generation;
    bindings.extend(commands.keymap.bindings.iter().filter_map(|binding| {
        let action = RunCommand {
            id: binding.command.into(),
            generation,
        };
        let predicate = predicate(context(binding.command));
        load(&binding.keys, Box::new(action), predicate, cx)
    }));
    cx.bind_keys(bindings);
}

/// Outro comando que já usa o atalho `keys`.
pub fn command_using(keys: &str, except: &str, cx: &App) -> Option<&'static str> {
    let wanted = strokes(keys)?;
    cx.global::<Commands>()
        .keymap
        .bindings
        .iter()
        .find(|binding| {
            binding.command != except && strokes(&binding.keys).as_ref() == Some(&wanted)
        })
        .map(|binding| binding.command)
}

/// Se o editor ou um componente também usa o atalho de `command`: com o foco
/// neles pode valer o deles.
pub fn used_elsewhere(command: &str, keys: &str, cx: &App) -> bool {
    // A busca do editor é a mesma coisa que o comando.
    if context(command) == NOTE_CONTEXT {
        return false;
    }
    let Some(wanted) = strokes(keys) else {
        return false;
    };
    cx.key_bindings().borrow().bindings().any(|binding| {
        let action = binding.action().as_any();
        binding.match_keystrokes(&wanted) == Some(false)
            && !action.is::<RunCommand>()
            && !action.is::<Unbind>()
            && !action.is::<NoAction>()
            && binding.predicate().is_some()
    })
}

/// Executa um comando pelo id.
pub fn run(workspace: &mut Workspace, id: &str, window: &mut Window, cx: &mut Context<Workspace>) {
    let handler = cx.global::<Commands>().registry.get(id).map(|c| c.run);
    if let Some(handler) = handler {
        handler(workspace, window, cx);
    }
}
