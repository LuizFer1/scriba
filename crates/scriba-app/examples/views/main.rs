//! A janela de verdade com um vault de demonstração, para ver as vistas de
//! tarefas, tempo, pomodoro e alarmes e os efeitos no sistema.
//!
//! ```text
//! cargo run -p scriba-app --example views -- PASTA_DO_VAULT PASTA_DE_CONFIG \
//!     CENA [--light] [--seconds N] [--plain]
//! ```
//!
//! Cenas: `tasks`, `report`, `report-sessions`, `timers`, `calendar`, `week`, `event`,
//! `event-new`,
//! `tasks-timer`, `timers-quiet`, `timers-missed`, `timers-paused`, `timers-idle`, `pomodoro-end`,
//! `alarm-dialog`, `alarm-edit`, `alarm-notice`, `unfinished`, `graph`, `graph-zoom`, `graph-local`,
//! `graph-tasks`, `query-blocks`, `base`, `base-embed`, `fields`, `fields-reading`, `background`,
//! `autostart`, `obsidian-prompt`, `updates-ready`, `mermaid`, `mermaid-kinds`,
//! `mermaid-states`, `mermaid-typing`, `community` (os plugins que estiverem na
//! configuração, e o catálogo da pasta `catalog` dela, se houver),
//! `community-install` (o da pasta `novo` dela), `community-note` e
//! `community-reading` (a nota `Plugins.md` do vault, com o painel das palavras
//! repetidas). As duas pastas são
//! criadas se preciso; não use um vault nem uma configuração de verdade. A
//! faixa de baixo faz o papel da barra de status, que o shell ainda não abre às
//! vistas.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use scriba_app::app;
use scriba_app::settings::{LanguageChoice, Settings, ThemeChoice};
use scriba_app::settings_page::SettingsView;
use scriba_app::update;
use scriba_app::views::{self, host};
use scriba_app::workspace::Workspace;
use scriba_app::workspace::note_view::NoteMode;
use scriba_community::Records;
use scriba_core::update::{Checked, Version};
use scriba_core::vault::VaultPath;
use scriba_plugin_calendar::event_dialog::{Target, open_event_dialog};
use scriba_plugin_community::install_from;
use scriba_plugin_graph::graph::GraphView;
use scriba_plugin_graph::graph_model::{ColorBy, EdgeStyle, NodeKind};
use scriba_plugin_timers::timers;
use scriba_plugin_timers::timers_panel::new_alarm_dialog;

mod catalog;
mod demo;
use demo::*;

async fn pause(cx: &mut AsyncApp, millis: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(millis))
        .await;
}

fn press(window: AnyWindowHandle, keys: &'static str, cx: &mut AsyncApp) {
    for key in keys.split(' ') {
        let keystroke = Keystroke::parse(key).expect("tecla do roteiro");
        let _ = window.update(cx, |_, window, cx| {
            window.draw(cx).clear(cx);
            window.dispatch_keystroke(keystroke, cx);
        });
    }
}

/// Botão apertado no ponto `from` e o ponteiro levado a `to`, sem soltar. Os
/// eventos vão para a janela do exemplo: o ponteiro de verdade não se move.
fn hold(
    window: AnyWindowHandle,
    from: Point<Pixels>,
    to: Point<Pixels>,
    button: MouseButton,
    modifiers: Modifiers,
    cx: &mut AsyncApp,
) {
    let _ = window.update(cx, |_, window, cx| {
        let down = MouseDownEvent {
            button,
            position: from,
            modifiers,
            click_count: 1,
            first_mouse: false,
        };
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
        window.draw(cx).clear(cx);
        let drag = MouseMoveEvent {
            position: to,
            pressed_button: Some(button),
            modifiers,
        };
        window.dispatch_event(PlatformInput::MouseMove(drag), cx);
    });
}

/// O ponteiro levado a `at`, sem botão: o que estiver ali fica sob ele.
fn hover(window: AnyWindowHandle, at: Point<Pixels>, cx: &mut AsyncApp) {
    let _ = window.update(cx, |_, window, cx| {
        window.draw(cx).clear(cx);
        let event = MouseMoveEvent {
            position: at,
            pressed_button: None,
            modifiers: Modifiers::none(),
        };
        window.dispatch_event(PlatformInput::MouseMove(event), cx);
    });
}

/// O ponteiro sobre o primeiro nó que `pick` aceita.
fn hover_node(
    window: AnyWindowHandle,
    graph: &Entity<GraphView>,
    pick: impl Fn(&scriba_plugin_graph::graph_model::Node) -> bool,
    cx: &mut AsyncApp,
) {
    if let Some(at) = node_where(graph, pick, cx) {
        hover(window, at, cx);
    }
}

/// Onde está, na janela, o primeiro nó que `pick` aceita.
fn node_where(
    graph: &Entity<GraphView>,
    pick: impl Fn(&scriba_plugin_graph::graph_model::Node) -> bool,
    cx: &mut AsyncApp,
) -> Option<Point<Pixels>> {
    cx.update(|cx| {
        let graph = graph.read(cx);
        let node = graph.data().nodes.iter().position(pick)?;
        graph.node_on_screen(node)
    })
}

/// Dois nós para um arrasto com Shift: um que fecharia um ciclo (`cycle`) ou
/// um que pode virar dependência.
fn link_ends(
    graph: &Entity<GraphView>,
    cycle: bool,
    cx: &mut App,
) -> Option<(Point<Pixels>, Point<Pixels>)> {
    let graph = graph.read(cx);
    let data = graph.data();
    let depends: Vec<_> = data
        .edges
        .iter()
        .filter(|edge| edge.style == EdgeStyle::Depends && !edge.cycle)
        .collect();
    let (from, to) = if cycle {
        // O pré-requisito passaria a depender de quem depende dele.
        let edge = depends.first()?;
        (edge.to as usize, edge.from as usize)
    } else {
        let free: Vec<usize> = (0..data.nodes.len())
            .filter(|&node| {
                data.degree(node) == 0
                    && matches!(data.nodes[node].kind, NodeKind::Task { done: false, .. })
            })
            .collect();
        (*free.first()?, *free.get(1)?)
    };
    Some((graph.node_on_screen(from)?, graph.node_on_screen(to)?))
}

async fn play(
    scene: String,
    window: AnyWindowHandle,
    workspace: Entity<Workspace>,
    graph: Rc<RefCell<Option<Entity<GraphView>>>>,
    cx: &mut AsyncApp,
) {
    pause(cx, 1500).await;
    let open = |id: &'static str, cx: &mut AsyncApp| {
        let workspace = workspace.clone();
        let _ = window.update(cx, |_, window, cx| {
            workspace.update(cx, |workspace, cx| workspace.open_view(id, window, cx));
        });
    };
    match scene.as_str() {
        "tasks" => {
            open(views::TASKS_VIEW, cx);
            pause(cx, 400).await;
            // Conta tempo na primeira e abre as datas da segunda.
            press(window, "down s down", cx);
            pause(cx, 300).await;
            press(window, "d", cx);
        }
        // Conta tempo na segunda tarefa, que já tem total, com a lista à vista.
        "tasks-timer" => {
            open(views::TASKS_VIEW, cx);
            pause(cx, 400).await;
            press(window, "down down s", cx);
        }
        "report" => open(views::REPORT_VIEW, cx),
        "report-sessions" => {
            open(views::REPORT_VIEW, cx);
            pause(cx, 400).await;
            let _ = window.update(cx, |_, window, cx| {
                scriba_plugin_tracking::report_sessions::add_in_current(window, cx)
            });
        }
        "calendar" => open(views::CALENDAR_VIEW, cx),
        "week" => {
            open(views::CALENDAR_VIEW, cx);
            pause(cx, 400).await;
            press(window, "w", cx);
        }
        "event-new" => {
            open(views::CALENDAR_VIEW, cx);
            pause(cx, 400).await;
            press(window, "n", cx);
        }
        "event" => {
            open(views::CALENDAR_VIEW, cx);
            pause(cx, 400).await;
            press(window, "w", cx);
            pause(cx, 300).await;
            let _ = window.update(cx, |_, window, cx| {
                let path = "Eventos/Planejamento da semana.md";
                if let Ok(path) = VaultPath::new(path) {
                    open_event_dialog(Target::Existing(path), window, cx);
                }
            });
        }
        // Um alarme diário no formulário de evento, com o aviso de série.
        "alarm-edit" => {
            let _ = window.update(cx, |_, window, cx| {
                if let Ok(path) = VaultPath::new("Eventos/Ligar para o dentista.md") {
                    open_event_dialog(Target::Existing(path), window, cx);
                }
            });
        }
        "graph" | "graph-color" | "graph-tags" => {
            // Com uma nota aberta, que o grafo mostra como a atual.
            let _ = window.update(cx, |_, window, cx| {
                if let Ok(path) = VaultPath::new("Projetos/Scriba.md") {
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_note(&path, false, window, cx);
                    });
                }
            });
            pause(cx, 600).await;
            open(views::GRAPH_VIEW, cx);
            pause(cx, 600).await;
            if scene == "graph" {
                return;
            }
            let Some(graph) = graph.borrow().clone() else {
                return;
            };
            cx.update(|cx| {
                graph.update(cx, |graph, cx| {
                    if scene == "graph-tags" {
                        graph.set_tags(true, cx);
                    } else {
                        graph.set_color_by(ColorBy::Folder, cx);
                    }
                });
            });
            if scene == "graph-tags" {
                // A dica da nota sob o ponteiro.
                pause(cx, 2500).await;
                // Uma nota com link para uma que não existe, se houver.
                let wanted = cx.update(|cx| {
                    let data = graph.read(cx).data();
                    let ghost = |other: &u32| data.nodes[*other as usize].kind == NodeKind::Ghost;
                    let linked = (0..data.nodes.len()).find(|&node| {
                        data.nodes[node].kind == NodeKind::Note
                            && data.adjacency[node].iter().any(ghost)
                    });
                    linked.map_or_else(
                        || "Casa nova".to_owned(),
                        |node| data.nodes[node].label.clone(),
                    )
                });
                let pick = |node: &scriba_plugin_graph::graph_model::Node| node.label == wanted;
                hover_node(window, &graph, pick, cx);
            }
            if scene == "graph-color" {
                // Fixa o nó mais ligado, para o marcador aparecer.
                pause(cx, 2500).await;
                let at = cx.update(|cx| {
                    let graph = graph.read(cx);
                    let data = graph.data();
                    let node = (0..data.nodes.len()).max_by_key(|&node| data.degree(node))?;
                    graph.node_on_screen(node)
                });
                if let Some(at) = at {
                    hold(window, at, at, MouseButton::Right, Modifiers::none(), cx);
                    pause(cx, 400).await;
                    press(window, "down enter", cx);
                    // O ponteiro sai do nó, para o destaque não encobrir as cores.
                    hover(window, point(px(400.), px(300.)), cx);
                }
            }
        }
        "graph-link" | "graph-cycle" => {
            open(views::GRAPH_VIEW, cx);
            pause(cx, 600).await;
            press(window, "t", cx);
            pause(cx, 2500).await;
            let Some(graph) = graph.borrow().clone() else {
                return;
            };
            let ends = cx.update(|cx| link_ends(&graph, scene == "graph-cycle", cx));
            if let Some((from, to)) = ends {
                hold(window, from, to, MouseButton::Left, Modifiers::shift(), cx);
            }
        }
        "graph-zoom" => {
            open(views::GRAPH_VIEW, cx);
            pause(cx, 1500).await;
            press(window, "+ + +", cx);
        }
        "graph-local" => {
            let _ = window.update(cx, |_, window, cx| {
                if let Ok(path) = VaultPath::new("Projetos/Casa nova.md") {
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_note(&path, false, window, cx);
                    });
                }
            });
            pause(cx, 600).await;
            open(views::GRAPH_VIEW, cx);
            pause(cx, 600).await;
            press(window, "l", cx);
        }
        "graph-tasks" => {
            open(views::GRAPH_VIEW, cx);
            pause(cx, 600).await;
            press(window, "t", cx);
            // Sob o ponteiro, a tarefa bloqueada diz pelo que espera.
            pause(cx, 1500).await;
            let Some(graph) = graph.borrow().clone() else {
                return;
            };
            let blocked = |node: &scriba_plugin_graph::graph_model::Node| {
                matches!(
                    node.kind,
                    NodeKind::Task {
                        blocked: true,
                        done: false,
                        cycle: false
                    }
                )
            };
            hover_node(window, &graph, blocked, cx);
        }
        "properties" => {
            let _ = window.update(cx, |_, window, cx| {
                if let Ok(path) = VaultPath::new("Ata.md") {
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_note(&path, false, window, cx);
                    });
                }
            });
        }
        // As etiquetas de prazo dentro do editor, uma vencida e uma concluída.
        "fields" | "fields-reading" => {
            let reading = scene == "fields-reading";
            let _ = window.update(cx, |_, window, cx| {
                if let Ok(path) = VaultPath::new("Casa.md") {
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_note(&path, false, window, cx);
                        if reading {
                            workspace.set_mode(NoteMode::Reading, window, cx);
                        }
                    });
                }
            });
        }
        "community-note" | "community-reading" => {
            // Os plugins são lidos depois que a janela abre.
            pause(cx, 1500).await;
            let reading = scene == "community-reading";
            let _ = window.update(cx, |_, window, cx| {
                if let Ok(path) = VaultPath::new("Plugins.md") {
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_note(&path, false, window, cx);
                        if reading {
                            workspace.set_mode(NoteMode::Reading, window, cx);
                        }
                    });
                }
            });
            open("community.palavras-repetidas.words", cx);
        }
        "query-blocks" | "base" | "base-embed" => {
            let file = match scene.as_str() {
                "query-blocks" => "Painel.md",
                "base" => "Projetos.base",
                _ => "Resumo.md",
            };
            let _ = window.update(cx, |_, window, cx| {
                if let Ok(path) = VaultPath::new(file) {
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_note(&path, false, window, cx);
                    });
                }
            });
        }
        "mermaid" | "mermaid-kinds" | "mermaid-states" | "mermaid-typing" => {
            let file = match scene.as_str() {
                "mermaid" => "Projetos/Publicação.md",
                "mermaid-kinds" => "Tipos.md",
                "mermaid-states" => "Estados.md",
                _ => "Digitando.md",
            };
            let _ = window.update(cx, |_, window, cx| {
                if let Ok(path) = VaultPath::new(file) {
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_note(&path, false, window, cx);
                    });
                }
            });
            if scene == "mermaid-typing" {
                pause(cx, 1200).await;
                press(window, "ctrl-end up up", cx);
                pause(cx, 1200).await;
                press(window, "end backspace", cx);
            }
        }
        "obsidian-prompt" => {
            let _ = window.update(cx, |_, window, cx| {
                let folder = std::env::temp_dir().join("Cofre Obsidian");
                let note = folder.join("Ideias.md");
                workspace.update(cx, |workspace, cx| {
                    workspace.ask_obsidian(note, folder, window, cx);
                });
            });
        }
        "alarm-dialog" => {
            let _ = window.update(cx, |_, window, cx| {
                new_alarm_dialog("Regar as plantas".into(), None, window, cx);
            });
        }
        "timers" | "timers-quiet" | "timers-missed" | "timers-paused" => {
            open(views::TIMERS_VIEW, cx);
            let paused = scene == "timers-paused";
            cx.update(|cx| {
                let timers = timers::shared(cx);
                timers.update(cx, |timers, cx| {
                    let note = Some("Trabalho/Relatório trimestral.md".to_owned());
                    timers.set_task(Some("vendas".into()), note, cx);
                    timers.start(cx);
                    timers.add_countdown(8 * 60, Some("Chá".into()), cx);
                    timers.add_countdown(20 * 60, Some("Reunião".into()), cx);
                    timers.toggle_stopwatch(cx);
                });
            });
            if paused {
                // Pausa depois de contar um pouco, para os tempos ficarem guardados.
                pause(cx, 2500).await;
                cx.update(|cx| {
                    let timers = timers::shared(cx);
                    timers.update(cx, |timers, cx| {
                        timers.pause(cx);
                        timers.toggle_countdown(0, cx);
                        timers.toggle_stopwatch(cx);
                    });
                });
            }
        }
        "timers-idle" => open(views::TIMERS_VIEW, cx),
        // O fim de uma fase: o relógio salta para o fim do foco e o tique dá o
        // aviso; a pausa curta começa como quem clica em Iniciar.
        "pomodoro-end" => {
            cx.update(|cx| {
                let timers = timers::shared(cx);
                timers.update(cx, |timers, cx| timers.start(cx));
                let ahead = jiff::SignedDuration::from_secs(25 * 60 + 1);
                host::set_clock(cx, move || &jiff::Zoned::now() + ahead);
            });
            pause(cx, 1500).await;
            cx.update(|cx| {
                let timers = timers::shared(cx);
                timers.update(cx, |timers, cx| timers.start(cx));
            });
        }
        // Com "em segundo plano" ligado, um roteiro de fora fecha a janela; no
        // fim ela é trazida de volta como o shell faz numa segunda execução.
        "background" => {
            pause(cx, 9000).await;
            let done = window.update(cx, |_, window, cx| {
                cx.activate(true);
                window.activate_window();
            });
            println!("activate_window chamado: {}", done.is_ok());
        }
        // As configurações em Atualizações com uma versão já baixada.
        "community" | "community-install" => {
            let _ = window.update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    workspace.open_settings(SettingsView::show_community_plugins, window, cx);
                });
            });
            if scene == "community-install" {
                pause(cx, 800).await;
                let folder = cx
                    .update(|cx| app::config_folder(cx))
                    .map(|it| it.join("novo"));
                cx.update(|cx| install_from(folder.expect("a configuração"), cx));
            }
        }
        "updates-ready" => {
            let _ = window.update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    scriba_app::commands::shell::run(workspace, "settings.open", window, cx);
                    let view = workspace.view("settings", window, cx);
                    if let Some(settings) =
                        view.and_then(|view| view.downcast::<SettingsView>().ok())
                    {
                        settings.update(cx, |settings, cx| settings.select(6, cx));
                    }
                });
            });
        }
        "autostart" => {
            cx.update(|cx| {
                let effects = host::effects(cx);
                println!("ligar: {:?}", effects.set_autostart(true));
            });
            pause(cx, 4000).await;
            cx.update(|cx| {
                let effects = host::effects(cx);
                println!("desligar: {:?}", effects.set_autostart(false));
            });
        }
        _ => {}
    }
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let (Some(vault), Some(config), Some(scene)) =
        (arguments.next(), arguments.next(), arguments.next())
    else {
        eprintln!("uso: views VAULT CONFIG CENA [--light] [--seconds N]");
        return;
    };
    let rest: Vec<String> = arguments.collect();
    let light = rest.iter().any(|arg| arg == "--light");
    // Fecha sozinho, para um roteiro nunca deixar janela aberta.
    let seconds: u64 = rest
        .iter()
        .position(|arg| arg == "--seconds")
        .and_then(|at| rest.get(at + 1))
        .and_then(|value| value.parse().ok())
        .unwrap_or(60);
    let (vault, config) = (PathBuf::from(vault), PathBuf::from(config));
    // `--plain`: o vault já está pronto e nada de demonstração entra nele.
    let plain = rest.iter().any(|arg| arg == "--plain");
    let demo = if plain {
        Ok(())
    } else {
        demo_vault(&vault).and_then(|()| demo_events(&vault))
    };
    let prepared = demo
        .and_then(|()| std::fs::create_dir_all(&config))
        .and_then(|()| match scene.as_str() {
            _ if plain => Ok(()),
            "timers" | "alarm-notice" | "pomodoro-end" => due_alarm(&vault),
            "timers-missed" => due_alarm(&vault).and_then(|()| missed_alarm(&vault)),
            "alarm-edit" => missed_alarm(&vault),
            "unfinished" => left_running(&vault),
            graph if graph.starts_with("graph") => demo_graph(&vault),
            "query-blocks" | "base" | "base-embed" => demo_queries(&vault),
            scene if scene.starts_with("mermaid") => demo_diagrams(&vault),
            "properties" => std::fs::write(
                vault.join("Ata.md"),
                concat!(
                    "---\ntitle: Ata da reunião\ndate: 2026-12-10\n",
                    "tags: [trabalho, planejamento/trimestre]\n",
                    "attendees:\n  - Ana\n  - Bruno\nstatus: rascunho\n---\n\n",
                    "# Ata\n\n- [ ] Enviar o resumo\n- Próxima reunião na [[Casa]]\n",
                ),
            ),
            _ => Ok(()),
        });
    if let Err(error) = prepared {
        eprintln!("não foi possível preparar as pastas: {error}");
        return;
    }

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            let graph: Rc<RefCell<Option<Entity<GraphView>>>> = Rc::default();
            let slot = graph.clone();
            cx.observe_new::<GraphView>(move |_, _, cx| *slot.borrow_mut() = Some(cx.entity()))
                .detach();
            let mut settings = Settings::default();
            settings.appearance.theme = if light {
                ThemeChoice::Light
            } else {
                ThemeChoice::Dark
            };
            settings.appearance.language = LanguageChoice::PtBr;
            settings.run_in_background = scene == "background";
            if scene.starts_with("mermaid") {
                settings.plugins.insert("mermaid".into(), true);
            }
            // Na lista, um fica desligado, para as duas aparências do interruptor.
            for id in Records::load(&config).plugins.into_keys() {
                let on = id != "nota-ao-acaso" || scene != "community";
                settings.plugins.insert(format!("community.{id}"), on);
            }
            let published = config.join("catalog");
            if published.exists()
                && let Err(error) = catalog::serve(published, cx)
            {
                eprintln!("sem o catálogo da cena: {error}");
            }
            scriba_app::init(cx, settings, Some(config.clone()));
            if scene == "updates-ready" {
                let ready = || Ok(Checked::Ready(Version::new(0, 2, 1)));
                let state_dir = config.join("updates");
                update::init(
                    cx,
                    Some(update::Source {
                        check: Arc::new(ready),
                        state_dir,
                    }),
                );
            }
            // Identidade própria, para não se misturar com a do aplicativo.
            cx.set_app_identity("app.scriba.Example", "Scriba (exemplo)");
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1180.), px(740.)),
                    cx,
                ))),
                focus: !app::no_focus(),
                ..gpui_kit::component::TitleBar::window_options()
            };
            let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                if app::no_focus() {
                    scriba_app::views::park_offscreen(window);
                }
                cx.new(|cx| Workspace::new(window, cx))
            });
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_secs(seconds))
                    .await;
                cx.update(|cx| cx.quit());
            })
            .detach();
            cx.spawn(async move |cx| {
                let (window, workspace) = match opened.await {
                    Ok(opened) => opened,
                    Err(error) => {
                        eprintln!("não foi possível abrir a janela: {error}");
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                let target: &Path = &vault;
                let _ = window.update(cx, |_, window, cx| {
                    cx.activate(true);
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_external(target, window, cx);
                    });
                });
                play(scene, window, workspace, graph, cx).await;
            })
            .detach();
        });
}
