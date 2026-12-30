//! O que as vistas precisam do shell e do sistema e que ainda não tem gancho
//! próprio: relógio, efeitos no sistema operacional, estado fora do vault,
//! itens de barra de status e a janela principal.

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::*;
use jiff::Zoned;
use jiff::civil::Date;
use serde_json::Value;

use super::system::SystemEffects;
use crate::app;
use crate::plugins::{Registrar, enabled};
use crate::workspace::Workspace;

/// Os itens que a base põe no menu da bandeja.
pub const TRAY_OPEN: &str = "app.open";
pub const TRAY_QUIT: &str = "app.quit";

/// Um item que uma feature põe no menu da bandeja.
#[derive(Clone, Copy)]
pub struct TrayEntry {
    pub id: &'static str,
    /// "Abrir" é 0 e "Sair" é 100.
    pub order: u8,
    /// O rótulo de agora e se dá para clicar; `None` tira o item do menu.
    pub label: fn(&App) -> Option<(SharedString, bool)>,
    pub run: fn(&mut App),
    /// O que acrescentar à dica do ícone.
    pub tooltip: fn(&App) -> Option<SharedString>,
}

/// Um item do menu da bandeja, como está agora.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayItem {
    pub id: &'static str,
    pub label: String,
    pub enabled: bool,
}

/// A única ação da bandeja: leva o id do item, como `RunCommand`.
#[derive(Clone, PartialEq, Default, Debug, gpui_kit::Action)]
#[action(namespace = scriba_tray, no_json)]
pub struct RunTray {
    pub id: SharedString,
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

/// Um indicador das vistas para a barra de status.
#[derive(Clone, Copy)]
pub struct StatusItem {
    pub id: &'static str,
    /// Posição na barra, da esquerda para a direita.
    pub order: u8,
    pub render: fn(&mut Window, &mut App) -> Option<AnyElement>,
}

/// O que a barra diz à direita com uma vista em foco.
type ViewStatus = fn(&AnyView, &App) -> Option<AnyElement>;

/// O nome da aba de uma vista que muda conforme o que mostra.
type ViewTitle = fn(&App) -> Option<SharedString>;

/// O que fazer com o clique numa notificação do sistema.
type NoticeClick = fn(SystemNotificationResponse, &mut App);

struct Host {
    clock: Rc<dyn Fn() -> Zoned>,
    effects: Rc<dyn Effects>,
    state_dir: Option<PathBuf>,
    live: bool,
    // Cada lista guarda o dono; quem a lê pula os desligados.
    status: Vec<(&'static str, StatusItem)>,
    /// Pelo id da vista.
    view_status: Vec<(&'static str, (&'static str, ViewStatus))>,
    view_titles: Vec<(&'static str, (&'static str, ViewTitle))>,
    tray: Vec<(&'static str, TrayEntry)>,
    /// Pelo começo das etiquetas de quem as mostra.
    notice_clicks: Vec<(&'static str, (&'static [&'static str], NoticeClick))>,
    workspace: Option<WeakEntity<Workspace>>,
    window: Option<AnyWindowHandle>,
}

impl Global for Host {}

pub(super) fn init(cx: &mut App) {
    let live = app::persists(cx);
    let dir = app::config_folder(cx);
    let effects: Rc<dyn Effects> = if live {
        Rc::new(SystemEffects::default())
    } else {
        Rc::new(NoEffects)
    };
    // Antes de qualquer aviso: sem identidade o sistema os descarta. Só escreve
    // no registro do Windows quando o primeiro é mostrado.
    cx.set_app_identity("app.scriba.Scriba", "Scriba");
    // O sistema aceita um tratador só; cada plugin registra o seu aqui.
    cx.on_system_notification_response(notice_clicked);
    cx.set_global(Host {
        clock: Rc::new(Zoned::now),
        effects,
        state_dir: dir.map(|dir| dir.join("state")),
        live,
        status: Vec::new(),
        view_status: Vec::new(),
        view_titles: Vec::new(),
        tray: Vec::new(),
        notice_clicks: Vec::new(),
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
pub fn to_picker(date: Date) -> jiff1::civil::Date {
    jiff1::civil::date(date.year(), date.month(), date.day())
}

pub fn from_picker(date: jiff1::civil::Date) -> Date {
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

pub fn register_status_item(cx: &mut Registrar, item: StatusItem) {
    let owner = cx.owner();
    let status = &mut cx.global_mut::<Host>().status;
    if !status.iter().any(|(_, known)| known.id == item.id) {
        status.push((owner, item));
        status.sort_by_key(|(_, item)| item.order);
    }
}

/// Os indicadores ativos, na ordem de `order`; o shell os desenha na barra de
/// status.
pub fn render_status_items(window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let items: Vec<_> = enabled(cx, &cx.global::<Host>().status).collect();
    items
        .into_iter()
        .filter_map(|item| (item.render)(window, cx))
        .collect()
}

/// Registra o que a barra diz à direita com a vista `id` em foco, no lugar da
/// contagem de notas.
pub fn register_view_status(cx: &mut Registrar, id: &'static str, render: ViewStatus) {
    let owner = cx.owner();
    let status = &mut cx.global_mut::<Host>().view_status;
    if !status.iter().any(|(_, (known, _))| *known == id) {
        status.push((owner, (id, render)));
    }
}

/// O texto registrado para a vista `id`.
pub fn render_view_status(id: &str, view: &AnyView, cx: &App) -> Option<AnyElement> {
    let mut status = enabled(cx, &cx.global::<Host>().view_status);
    let (_, render) = status.find(|(known, _)| *known == id)?;
    render(view, cx)
}

/// Registra o nome da aba da vista `id`, no lugar do título dela.
pub fn register_view_title(cx: &mut Registrar, id: &'static str, title: ViewTitle) {
    let owner = cx.owner();
    let titles = &mut cx.global_mut::<Host>().view_titles;
    if !titles.iter().any(|(_, (known, _))| *known == id) {
        titles.push((owner, (id, title)));
    }
}

/// O nome que a vista `id` dá à aba agora.
pub fn view_title(id: &str, cx: &App) -> Option<SharedString> {
    let mut titles = enabled(cx, &cx.global::<Host>().view_titles);
    let (_, title) = titles.find(|(known, _)| *known == id)?;
    title(cx)
}

pub fn register_tray_entry(cx: &mut Registrar, entry: TrayEntry) {
    let owner = cx.owner();
    let tray = &mut cx.global_mut::<Host>().tray;
    if !tray.iter().any(|(_, known)| known.id == entry.id) {
        tray.push((owner, entry));
        tray.sort_by_key(|(_, entry)| entry.order);
    }
}

/// Os itens dos donos ligados, na ordem do menu.
pub fn tray_entries(cx: &App) -> Vec<TrayEntry> {
    enabled(cx, &cx.global::<Host>().tray).collect()
}

/// Registra quem trata os cliques nas notificações do sistema cuja etiqueta
/// começa por uma de `tags`.
pub fn register_notice_click(
    cx: &mut Registrar,
    tags: &'static [&'static str],
    clicked: NoticeClick,
) {
    let owner = cx.owner();
    let clicks = &mut cx.global_mut::<Host>().notice_clicks;
    if !clicks.iter().any(|(_, (known, _))| *known == tags) {
        clicks.push((owner, (tags, clicked)));
    }
}

/// Uma notificação pode ser clicada depois de o plugin dela sair.
fn notice_clicked(response: SystemNotificationResponse, cx: &mut App) {
    let clicked = enabled(cx, &cx.global::<Host>().notice_clicks)
        .find(|(tags, _)| tags.iter().any(|tag| response.tag.starts_with(tag)));
    if let Some((_, clicked)) = clicked {
        clicked(response, cx);
    }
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
    // Com SCRIBA_NO_FOCUS a janela fica onde está, sem tomar o foco.
    if crate::app::no_focus() {
        return;
    }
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
