//! Plugins que entram e saem com o app aberto. Os outros se registram uma vez,
//! ao iniciar; estes chegam já prontos, e tudo o que trouxeram sai junto.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;
use std::sync::{LazyLock, Mutex, PoisonError};

use gpui_kit::assets::IconName;
use gpui_kit::{AnyView, App, Context, Global, Window};

use crate::app::AppState;
use crate::commands::{Command, shell};
use crate::i18n;
use crate::plugins::Registrar;
use crate::workspace::Workspace;
use crate::workspace::panels::{self, PanelContext, Placement, ViewSpec, register_view};

pub use crate::i18n::Words;

/// O que um comando de um convidado faz.
pub type Run = Rc<dyn Fn(&mut Workspace, &mut Window, &mut Context<Workspace>)>;

/// Um plugin que chega com o app aberto. Os ids dos comandos e das vistas
/// ganham o dele na frente, e são de todos: cada vista também é um comando, que
/// a abre.
pub struct Guest {
    pub id: String,
    pub title: Words,
    pub commands: Vec<GuestCommand>,
    pub views: Vec<GuestView>,
}

pub struct GuestCommand {
    pub id: String,
    pub title: Words,
    /// O atalho sugerido: só vale se ninguém o usa.
    pub keys: Option<String>,
    pub run: Run,
}

pub struct GuestView {
    pub id: String,
    pub title: Words,
    pub icon: IconName,
    pub placement: Placement,
    /// Um só serve a várias vistas: [`PanelContext::view`] diz qual é.
    pub build: fn(&PanelContext, &mut Window, &mut App) -> AnyView,
}

/// Quem está aqui agora, e quantas vezes a lista mudou.
#[derive(Default)]
struct Guests {
    ids: BTreeSet<&'static str>,
    revision: u64,
}

impl Global for Guests {}

/// Recebe `guest`, no lugar de outro com o mesmo id. Fica desligado até a
/// pessoa o ligar.
pub fn join(cx: &mut App, guest: Guest) {
    let id = keep(&guest.id);
    forget(cx, id);
    let mut texts = BTreeMap::from([(format!("plugin.{id}.title"), guest.title)]);
    for command in guest.commands {
        let name = keep(&format!("{id}.{}", command.id));
        texts.insert(name.to_owned(), command.title);
        let free = command.keys.filter(|keys| !shell::is_taken(keys, cx));
        let keys: &'static [&'static str] = match free {
            Some(keys) => Box::leak(Box::new([keep(&keys)])),
            None => &[],
        };
        let command = Command::new(name, name, keys, command.run);
        shell::register_run(&mut Registrar::new(id, cx), command);
    }
    for view in guest.views {
        let name = keep(&format!("{id}.{}", view.id));
        texts.insert(name.to_owned(), view.title);
        let spec = ViewSpec {
            id: name,
            title_key: name,
            icon: view.icon,
            placement: view.placement,
            rail: false,
            build: view.build,
        };
        let registrar = &mut Registrar::new(id, cx);
        register_view(registrar, spec);
        // É por aqui que se chega a uma que não tem botão em lugar nenhum.
        let open: Run = Rc::new(move |workspace, window, cx| workspace.open_view(name, window, cx));
        shell::register_run(registrar, Command::new(name, name, &[], open));
    }
    i18n::lend(id, texts);
    cx.default_global::<Guests>().ids.insert(id);
    changed(cx);
}

/// Tira o convidado `id` e tudo o que ele trouxe. A escolha de ligado ou
/// desligado fica com quem a gravou.
pub fn leave(cx: &mut App, id: &str) {
    if is_guest(cx, id) {
        forget(cx, id);
        changed(cx);
    }
}

pub(crate) fn is_guest(cx: &App, id: &str) -> bool {
    cx.try_global::<Guests>()
        .is_some_and(|guests| guests.ids.contains(id))
}

/// Muda quando alguém entra ou sai.
pub(crate) fn revision(cx: &App) -> u64 {
    cx.try_global::<Guests>()
        .map_or(0, |guests| guests.revision)
}

fn forget(cx: &mut App, id: &str) {
    shell::unregister(cx, id);
    panels::unregister(cx, id);
    i18n::take_back(id);
    cx.default_global::<Guests>().ids.remove(id);
}

fn changed(cx: &mut App) {
    cx.default_global::<Guests>().revision += 1;
    shell::rebind(cx);
    // Quem observa as configurações se refaz: a janela confere a revisão.
    cx.global_mut::<AppState>();
}

/// O texto vivo até o fim do processo, que é o que os registros guardam. Cada
/// um é guardado uma vez, por mais que o plugin saia e volte.
pub fn keep(text: &str) -> &'static str {
    static KEPT: LazyLock<Mutex<BTreeSet<&'static str>>> = LazyLock::new(Mutex::default);
    let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = kept.get(text) {
        return known;
    }
    let text: &'static str = Box::leak(text.into());
    kept.insert(text);
    text
}
