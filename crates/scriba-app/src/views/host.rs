//! O que as vistas precisam do shell e do sistema e que ainda não tem gancho
//! próprio: relógio, efeitos no sistema operacional, estado fora do vault,
//! itens de barra de status e a janela principal.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::*;
use jiff::Zoned;
use jiff::civil::Date;
use serde_json::Value;

use super::system::SystemEffects;
use crate::app;
use crate::workspace::Workspace;

/// Um item do menu da bandeja.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayItem {
    pub command: TrayCommand,
    pub label: String,
    pub enabled: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayCommand {
    Open,
    ToggleTimer,
    TogglePomodoro,
    /// Só informa; não faz nada.
    Status,
    Quit,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrayModel {
    pub tooltip: String,
    pub items: Vec<TrayItem>,
}

/// Tudo o que mexe no sistema operacional. Os testes trocam por um falso.
pub trait Effects {
    fn play_sound(&self) {}
    fn set_autostart(&self, _enabled: bool) -> Result<(), String> {
        Ok(())
    }
    /// Esconde a janela; `false` se não dá para esconder.
    fn hide_window(&self, _window: &mut Window) -> bool {
        false
    }
    fn show_window(&self, _window: &mut Window) {}
    /// Cria ou atualiza o ícone da bandeja; `false` se não há bandeja.
    fn tray(&self, _model: &TrayModel, _cx: &mut App) -> bool {
        false
    }
}

/// Não faz nada: o padrão quando o aplicativo não grava nada (testes).
struct NoEffects;

impl Effects for NoEffects {}

/// Um indicador para a barra de status (o shell ainda não tem o gancho).
#[derive(Clone, Copy)]
pub struct StatusItem {
    pub id: &'static str,
    pub render: fn(&mut Window, &mut App) -> Option<AnyElement>,
}

struct Host {
    clock: Rc<dyn Fn() -> Zoned>,
    effects: Rc<dyn Effects>,
    state_dir: Option<PathBuf>,
    live: bool,
    status: Vec<StatusItem>,
    workspace: Option<WeakEntity<Workspace>>,
    window: Option<AnyWindowHandle>,
}

impl Global for Host {}

pub(super) fn init(cx: &mut App) {
    // O shell só informa se grava algo (a execução de verdade) por aqui.
    let dir = app::settings_file(cx).and_then(|file| file.parent().map(Path::to_owned));
    let live = dir.is_some();
    let effects: Rc<dyn Effects> = if live {
        Rc::new(SystemEffects::default())
    } else {
        Rc::new(NoEffects)
    };
    // Antes de qualquer aviso: sem identidade o sistema os descarta. Só escreve
    // no registro do Windows quando o primeiro é mostrado.
    cx.set_app_identity("app.scriba.Scriba", "Scriba");
    cx.set_global(Host {
        clock: Rc::new(Zoned::now),
        effects,
        state_dir: dir.map(|dir| dir.join("state")),
        live,
        status: Vec::new(),
        workspace: None,
        window: None,
    });
}

/// Troca o relógio (testes).
pub fn set_clock(cx: &mut App, clock: impl Fn() -> Zoned + 'static) {
    cx.global_mut::<Host>().clock = Rc::new(clock);
}

pub fn set_effects(cx: &mut App, effects: Rc<dyn Effects>) {
    cx.global_mut::<Host>().effects = effects;
}

/// Onde fica o estado do aplicativo fora do vault; `None` não grava.
pub fn set_state_dir(cx: &mut App, dir: Option<PathBuf>) {
    cx.global_mut::<Host>().state_dir = dir;
}

/// Se esta é a execução de verdade, que grava configurações.
pub fn is_live(cx: &App) -> bool {
    cx.global::<Host>().live
}

pub fn now(cx: &App) -> Zoned {
    let clock = cx.global::<Host>().clock.clone();
    clock()
}

pub fn today(cx: &App) -> Date {
    now(cx).date()
}

/// Os componentes de data usam o jiff 1; o resto do projeto, o 0.2.
pub(super) fn to_picker(date: Date) -> jiff1::civil::Date {
    jiff1::civil::date(date.year(), date.month(), date.day())
}

pub(super) fn from_picker(date: jiff1::civil::Date) -> Date {
    jiff::civil::date(date.year(), date.month(), date.day())
}

pub fn effects(cx: &App) -> Rc<dyn Effects> {
    cx.global::<Host>().effects.clone()
}

pub fn read_state(cx: &App, name: &str) -> Option<String> {
    let dir = cx.global::<Host>().state_dir.as_ref()?;
    std::fs::read_to_string(dir.join(name)).ok()
}

/// Grava por um arquivo temporário e renomeia por cima.
pub fn write_state(cx: &App, name: &str, text: &str) {
    let Some(dir) = cx.global::<Host>().state_dir.as_ref() else {
        return;
    };
    let path = dir.join(name);
    let temporary = path.with_extension("tmp");
    let result = std::fs::create_dir_all(dir)
        .and_then(|()| std::fs::write(&temporary, text))
        .and_then(|()| std::fs::rename(&temporary, &path));
    if let Err(error) = result {
        eprintln!("scriba: não foi possível gravar {name}: {error}");
    }
}

/// Uma chave das configurações que o shell não conhece (ele a preserva).
pub fn setting(cx: &App, key: &str) -> Option<Value> {
    app::settings(cx).unknown.get(key).cloned()
}

pub fn set_setting(cx: &mut App, key: &str, value: Value) {
    let key = key.to_owned();
    app::update_settings(cx, |settings| {
        settings.unknown.insert(key, value);
    });
}

pub fn register_status_item(cx: &mut App, item: StatusItem) {
    let status = &mut cx.global_mut::<Host>().status;
    if !status.iter().any(|known| known.id == item.id) {
        status.push(item);
    }
}

/// Os indicadores ativos, na ordem de registro. O shell deve incluí-los na
/// barra de status; enquanto isso as vistas os mostram no cabeçalho.
pub fn render_status_items(window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let items = cx.global::<Host>().status.clone();
    items
        .into_iter()
        .filter_map(|item| (item.render)(window, cx))
        .collect()
}

pub(super) fn set_main_window(
    cx: &mut App,
    workspace: WeakEntity<Workspace>,
    window: AnyWindowHandle,
) {
    let host = cx.global_mut::<Host>();
    host.workspace = Some(workspace);
    host.window = Some(window);
}

/// A janela principal, para quem está num evento dela (um diálogo, por exemplo).
pub fn workspace(cx: &App) -> Option<WeakEntity<Workspace>> {
    cx.global::<Host>().workspace.clone()
}

/// A janela principal, para quem age fora de um evento dela (bandeja, avisos,
/// temporizadores). Não chame de dentro de uma atualização da própria janela.
pub fn with_workspace<R>(
    cx: &mut App,
    run: impl FnOnce(&mut Workspace, &mut Window, &mut Context<Workspace>) -> R,
) -> Option<R> {
    let host = cx.global::<Host>();
    let workspace = host.workspace.clone()?.upgrade()?;
    let window = host.window?;
    window
        .update(cx, |_, window, cx| {
            workspace.update(cx, |workspace, cx| run(workspace, window, cx))
        })
        .ok()
}

/// Traz a janela de volta, esteja escondida, minimizada ou atrás de outras.
/// O shell pode chamar isto quando uma segunda execução pedir `Activate`.
pub fn show_main_window(cx: &mut App) {
    let effects = effects(cx);
    cx.activate(true);
    with_workspace(cx, |_, window, _| {
        effects.show_window(window);
        window.activate_window();
    });
}

/// Sai pedindo para gravar o que estiver pendente.
pub fn quit(cx: &mut App) {
    // Uma pergunta de gravação precisa aparecer.
    show_main_window(cx);
    let closed = with_workspace(cx, |workspace, window, cx| {
        workspace.request_window_close(window, cx)
    });
    if closed.unwrap_or(true) {
        cx.quit();
    }
}
