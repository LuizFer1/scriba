//! Os comandos da janela principal e seus atalhos.

mod list;

use std::borrow::Cow;
use std::rc::Rc;

use gpui_kit::*;

use super::{Command, CommandRegistry, Keymap, is_valid_keys, same_keys, strokes};
use crate::app;
use crate::editor::MarkdownEditor;
use crate::guests::Run;
use crate::plugins::{BASE, Registrar, is_on};
use crate::workspace::Workspace;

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

fn shared(command: Command<Handler>) -> Command<Run> {
    command.map(|run| Rc::new(run) as Run)
}

#[derive(Default)]
pub struct Commands {
    pub registry: CommandRegistry<Run>,
    /// Atalhos efetivos, depois do que o usuário configurou.
    pub keymap: Keymap,
    /// Muda a cada [`rebind`]: os atalhos de montagens anteriores não valem.
    pub generation: u64,
}

impl Global for Commands {}

/// Cria o registro com os comandos da base. Os das features entram depois, por
/// [`register_command`], e os atalhos em [`start`].
pub fn init(cx: &mut App) {
    let mut registry = CommandRegistry::default();
    for command in list::all() {
        registry.register(BASE, shared(command));
    }
    cx.set_global(Commands {
        registry,
        ..Commands::default()
    });
}

/// Registra o comando de uma feature, no fim; um id repetido é recusado.
pub fn register_command(cx: &mut Registrar, command: Command<Handler>) -> bool {
    register_run(cx, shared(command))
}

/// Como [`register_command`], para o que só se conhece com o app aberto.
pub(crate) fn register_run(cx: &mut Registrar, command: Command<Run>) -> bool {
    let owner = cx.owner();
    let commands = cx.global_mut::<Commands>();
    commands.registry.register(owner, command)
}

/// Como [`register_command`], depois de `anchor`.
pub fn register_command_after(cx: &mut Registrar, anchor: &str, command: Command<Handler>) -> bool {
    let owner = cx.owner();
    let commands = cx.global_mut::<Commands>();
    commands
        .registry
        .register_after(owner, anchor, shared(command))
}

/// Tira os comandos de `owner`; os atalhos dele saem no próximo [`rebind`].
pub(crate) fn unregister(cx: &mut App, owner: &str) {
    cx.global_mut::<Commands>().registry.remove(owner);
}

/// Se `keys` não é um atalho, ou já é de um comando, mesmo desligado, ou do
/// editor.
pub(crate) fn is_taken(keys: &str, cx: &App) -> bool {
    let overrides = &app::settings(cx).keybindings;
    let registry = &cx.global::<Commands>().registry;
    let stored = registry
        .iter_all()
        .flat_map(|(_, command, _)| command.stored_keys(overrides));
    !is_valid_keys(keys)
        || stored.into_iter().any(|own| same_keys(own, keys))
        || used_elsewhere("", keys, cx)
}

/// Com todos os comandos registrados: liga os atalhos e avisa os personalizados
/// que não valem (antes disso, o de uma feature pareceria inválido).
pub fn start(cx: &mut App) {
    load_keymap(cx);
    // O editor liga os atalhos dele quando o primeiro é criado. Criar um agora
    // faz os nossos virem depois, e valerem mais no mesmo contexto.
    cx.new(|cx| MarkdownEditor::new("", cx));
    bind(cx);
    for (command, keys) in &cx.global::<Commands>().keymap.rejected {
        eprintln!("scriba: atalho ignorado: {command} = \"{keys}\"");
    }
}

/// Junta os comandos ligados com o que o usuário configurou.
fn load_keymap(cx: &mut App) {
    cx.update_global::<Commands, _>(|commands, cx| {
        commands.registry.refresh(|owner| is_on(cx, owner));
        let settings = app::settings(cx);
        commands.keymap = commands
            .registry
            .keymap(&settings.keybindings, &settings.yielded_shortcuts);
    });
}

/// Refaz os atalhos depois que o usuário os mudou, sem reiniciar. O GPUI não
/// tira um atalho sem tirar também os do GPUI Kit e do editor: os antigos desta
/// janela continuam no mapa, mas com uma geração vencida, e passam a tecla
/// adiante. (Um `NoAction` não serve: num contexto mais fundo ele calaria
/// também os atalhos novos dos contextos de cima.)
pub fn rebind(cx: &mut App) {
    load_keymap(cx);
    cx.global_mut::<Commands>().generation += 1;
    bind(cx);
}

/// Onde o atalho do comando vale: os de formatação só com o foco no texto, os
/// de busca com o foco na nota, e os da vista de um plugin só nela (as letras
/// das ferramentas do quadro não valem ao digitar numa nota).
fn context(command: &str, commands: &Commands) -> Cow<'static, str> {
    if let Some(view) = commands.registry.view_context(command) {
        return format!("{KEY_CONTEXT} > {view}").into();
    }
    Cow::Borrowed(match command {
        "editor.find" | "editor.replace" => NOTE_CONTEXT,
        "editor.paste_plain"
        | "editor.move_item_up"
        | "editor.move_item_down"
        | "editor.copy_code_block" => TEXT_CONTEXT,
        _ if command.starts_with("format.") => TEXT_CONTEXT,
        _ => KEY_CONTEXT,
    })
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
        let predicate = predicate(&context(binding.command, commands));
        load(&binding.keys, Box::new(action), predicate, cx)
    }));
    cx.bind_keys(bindings);
}

/// Outro comando que já usa o atalho `keys`.
pub fn command_using(keys: &str, except: &str, cx: &App) -> Option<&'static str> {
    let wanted = strokes(keys)?;
    let commands = cx.global::<Commands>();
    commands
        .keymap
        .bindings
        .iter()
        .find(|binding| {
            binding.command != except
                && commands.registry.competes(binding.command, except)
                && strokes(&binding.keys).as_ref() == Some(&wanted)
        })
        .map(|binding| binding.command)
}

/// Se o editor ou um componente também usa o atalho de `command`: com o foco
/// neles pode valer o deles.
pub fn used_elsewhere(command: &str, keys: &str, cx: &App) -> bool {
    // A busca do editor é a mesma coisa que o comando, e na vista de um plugin,
    // como o quadro, não há texto.
    let commands = cx.global::<Commands>();
    let own = commands.registry.view_context(command);
    if own.is_some() || context(command, commands) == NOTE_CONTEXT {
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
    let handler = cx
        .global::<Commands>()
        .registry
        .get(id)
        .map(|c| c.run.clone());
    if let Some(handler) = handler {
        handler(workspace, window, cx);
    }
}
