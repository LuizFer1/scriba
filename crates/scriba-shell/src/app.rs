//! Estado do aplicativo (configurações), abertura da janela e ciclo de vida.

use std::cell::RefCell;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui_kit::component::TitleBar;
use gpui_kit::*;

use crate::plugins::{BASE, Plugin, Registrar, set_catalogue};
use crate::settings::{FILE_NAME, LanguageChoice, Settings, WindowRect, config_dir, local_dir};
use crate::single_instance::{self, Claim, Request, TooLarge};
use crate::workspace::Workspace;
use crate::{commands, i18n, settings_page, theme, update, workspace};

/// As configurações em uso. Quem as mostra observa este global.
pub struct AppState {
    settings: Settings,
    /// Onde gravar; `None` não grava (testes).
    dir: Option<PathBuf>,
}

impl Global for AppState {}

pub fn settings(cx: &App) -> &Settings {
    &cx.global::<AppState>().settings
}

/// Uma medida fixa da janela acompanhando o zoom da interface.
pub fn zoomed(cx: &App, size: f32) -> Pixels {
    px(size * settings(cx).appearance.zoom)
}

/// Se o que muda é gravado em disco. Falso nos testes, onde nada fora do vault
/// (arquivos, registro, bandeja) deve ser tocado.
pub fn persists(cx: &App) -> bool {
    cx.global::<AppState>().dir.is_some()
}

/// Onde guardar o cache do índice; `None` não guarda (testes).
pub fn index_cache_dir(cx: &App) -> Option<PathBuf> {
    let dir = cx.try_global::<AppState>()?.dir.as_ref()?;
    // Só o aplicativo de verdade usa a pasta de cache do usuário.
    let base = if *dir == config_dir() {
        local_dir()
    } else {
        dir.clone()
    };
    Some(base.join("index"))
}

/// Altera as configurações, grava e aplica o que mudou na aparência.
pub fn update_settings(cx: &mut App, change: impl FnOnce(&mut Settings)) {
    let state = cx.global_mut::<AppState>();
    let before = state.settings.appearance.clone();
    change(&mut state.settings);
    state.settings.sanitize();
    if let Some(dir) = &state.dir
        && let Err(error) = state.settings.save(dir)
    {
        eprintln!("scriba: não foi possível gravar as configurações: {error}");
    }
    if cx.global::<AppState>().settings.appearance != before {
        apply_appearance(None, cx);
    }
}

/// Onde as configurações são gravadas, para quem quiser editá-las à mão.
pub fn settings_file(cx: &mut App) -> Option<PathBuf> {
    let file = cx.global::<AppState>().dir.as_ref()?.join(FILE_NAME);
    // Garante que há o que abrir.
    update_settings(cx, |_| {});
    Some(file)
}

/// A pasta de configuração, ausente quando nada é gravado (testes).
pub fn config_folder(cx: &App) -> Option<PathBuf> {
    cx.global::<AppState>().dir.clone()
}

/// Abre a pasta de configuração no gerenciador de arquivos.
pub fn open_config_folder(cx: &App) {
    if let Some(folder) = config_folder(cx) {
        cx.open_with_system(&folder);
    }
}

/// Aplica tema, cor de destaque e idioma escolhidos.
pub fn apply_appearance(window: Option<&mut Window>, cx: &mut App) {
    apply_language(cx);
    theme::apply(&settings(cx).appearance.clone(), window, cx);
    cx.refresh_windows();
}

fn apply_language(cx: &App) {
    set_language(settings(cx).appearance.language);
}

pub fn set_language(choice: LanguageChoice) {
    i18n::set_language(match choice {
        LanguageChoice::System => i18n::Lang::system(),
        LanguageChoice::PtBr => i18n::Lang::PtBr,
        LanguageChoice::En => i18n::Lang::En,
    });
}

/// Prepara temas, idioma, vistas, plugins, comandos e atalhos. `gpui_kit::init`
/// vem antes. O idioma vem antes do theme.json para os avisos dele saírem no
/// idioma certo.
pub fn init(cx: &mut App, settings: Settings, dir: Option<PathBuf>, plugins: &[Plugin]) {
    let tokens_dir = dir.clone();
    cx.set_global(AppState { settings, dir });
    // Quem pergunta se um plugin está ligado olha do que ele precisa.
    set_catalogue(cx, plugins);
    apply_language(cx);
    theme::load_tokens(tokens_dir.as_deref(), cx);
    apply_appearance(None, cx);
    workspace::register_views(&mut Registrar::new(BASE, cx));
    commands::shell::init(cx);
    crate::views::runtime::init(cx);
    for plugin in plugins {
        i18n::add(plugin.locales);
        (plugin.register)(&mut Registrar::new(plugin.id, cx));
    }
    workspace::palette::bind_keys(cx);
    crate::views::tray::register(&mut Registrar::new(BASE, cx));
    crate::views::runtime::register(cx);
    settings_page::register(&mut Registrar::new(BASE, cx));
    commands::shell::start(cx);
}

/// O que abrir, conforme a linha de comando.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Launch {
    pub request: Option<Request>,
}

impl Launch {
    fn request(&self) -> Request {
        self.request.clone().unwrap_or(Request::Activate)
    }
}

/// Posição salva da janela, se ainda cai em alguma tela.
fn saved_bounds(rect: WindowRect, cx: &App) -> Option<WindowBounds> {
    let bounds = Bounds::new(
        point(px(rect.x), px(rect.y)),
        size(px(rect.width), px(rect.height)),
    );
    let visible = cx.displays().iter().any(|display| {
        let overlap = display.bounds().intersect(&bounds);
        overlap.size.width >= px(120.) && overlap.size.height >= px(80.)
    });
    visible.then_some(if rect.maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    })
}

/// Com esta variável a janela abre sem roubar o foco: serve para capturas de
/// tela feitas enquanto alguém usa o computador.
pub const NO_FOCUS_VAR: &str = "SCRIBA_NO_FOCUS";

/// Se a janela deve abrir sem foco (ver [`NO_FOCUS_VAR`]).
pub fn no_focus() -> bool {
    std::env::var_os(NO_FOCUS_VAR).is_some()
}

fn window_options(cx: &App) -> WindowOptions {
    let bounds = settings(cx)
        .window
        .and_then(|rect| saved_bounds(rect, cx))
        .unwrap_or_else(|| {
            WindowBounds::Windowed(Bounds::centered(None, size(px(1100.), px(720.)), cx))
        });
    WindowOptions {
        window_bounds: Some(bounds),
        window_min_size: Some(size(px(640.), px(420.))),
        app_id: Some("scriba".into()),
        // Só o X11 usa; no Windows o ícone vem do executável e no Wayland, do
        // arquivo `.desktop`.
        icon: window_icon(),
        focus: !no_focus(),
        ..TitleBar::window_options()
    }
}

fn window_icon() -> Option<std::sync::Arc<image::RgbaImage>> {
    let png = include_bytes!("../../../packaging/icon/scriba-256.png");
    let image = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    Some(std::sync::Arc::new(image.into_rgba8()))
}

/// A trava de instância única e o canal dos próximos lançamentos.
type Instance = (Option<File>, Option<async_channel::Receiver<Request>>);

/// `Ok(None)`: o pedido foi entregue a quem já estava aberto.
fn claim(dir: &Path, launch: &Launch) -> Result<Option<Instance>, TooLarge> {
    let request = launch.request();
    // O mesmo limite, com ou sem janela aberta.
    if !single_instance::fits(&request) {
        return Err(TooLarge);
    }
    // Falhar aqui não impede o aplicativo de abrir: só deixa de ser instância única.
    match single_instance::claim(dir, &request) {
        Ok(Claim::Forwarded) => Ok(None),
        Ok(Claim::Primary { guard, requests }) => Ok(Some((Some(guard), Some(requests)))),
        Err(error) => {
            eprintln!("scriba: instância única indisponível: {error}");
            Ok(Some((None, None)))
        }
    }
}

/// Executa o aplicativo até a última janela fechar.
pub fn run(launch: Launch, plugins: &'static [Plugin]) -> Result<(), TooLarge> {
    let dir = config_dir();
    let settings = Settings::load(&dir);
    let Some((mut guard, mut requests)) = claim(&dir, &launch)? else {
        // Uma versão recém-trocada que só entregou o pedido também subiu.
        update::report_started();
        return Ok(());
    };
    // A troca de versão, só por quem tem a trava e antes de qualquer janela. A
    // trava é solta para o executável novo poder pegá-la.
    if guard.is_some()
        && let Some(applied) = update::apply_staged(settings.auto_update)
    {
        drop((guard.take(), requests.take()));
        if update::hand_over(&applied) {
            return Ok(());
        }
        let Some(again) = claim(&dir, &launch)? else {
            return Ok(());
        };
        (guard, requests) = again;
    }
    // Solta só depois que o aplicativo sai.
    let guard = Rc::new(RefCell::new(guard));
    let held = guard.clone();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            init(cx, settings, Some(dir.clone()), plugins);
            theme::watch::start(&dir, cx);
            update::init(cx, update::real_source());
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let options = window_options(cx);
            let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                if no_focus() {
                    crate::views::system::park_offscreen(window);
                }
                cx.new(|cx| Workspace::launch(launch, window, cx))
            });
            cx.spawn(async move |cx| {
                // O arquivo travado vive enquanto o aplicativo.
                let _guard = held;
                let (window, workspace) = match opened.await {
                    Ok(opened) => opened,
                    Err(error) => {
                        eprintln!("scriba: não foi possível abrir a janela: {error}");
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                cx.update(update::confirm_start);
                let Some(requests) = requests else {
                    // Sem canal, só resta segurar a trava.
                    std::future::pending::<()>().await;
                    return;
                };
                while let Ok(request) = requests.recv().await {
                    // Pode estar escondida na bandeja; o MCP gravar não a traz.
                    if !matches!(request, Request::Changed(_)) {
                        cx.update(crate::views::host::show_main_window);
                    }
                    let delivered = window.update(cx, |_, window, cx| {
                        workspace.update(cx, |workspace, cx| match request {
                            Request::Open(path) => workspace.open_external(&path, window, cx),
                            Request::Run(external) => workspace.run_external(external, window, cx),
                            Request::Changed(paths) => {
                                workspace.external_changed(paths, window, cx)
                            }
                            Request::Activate => {}
                        });
                    });
                    if delivered.is_err() {
                        break;
                    }
                }
            })
            .detach();
            if !no_focus() {
                cx.activate(true);
            }
        });
    guard.borrow_mut().take();
    update::relaunch_if_asked();
    Ok(())
}
