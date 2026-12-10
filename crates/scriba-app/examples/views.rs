//! A janela de verdade com um vault de demonstração, para ver as vistas de
//! tarefas, tempo, pomodoro e alarmes e os efeitos no sistema.
//!
//! ```text
//! cargo run -p scriba-app --example views -- PASTA_DO_VAULT PASTA_DE_CONFIG \
//!     CENA [--light] [--seconds N] [--plain]
//! ```
//!
//! Cenas: `tasks`, `report`, `timers`, `calendar`, `week`, `event`,
//! `alarm-dialog`, `unfinished`, `graph`, `graph-zoom`, `graph-local`,
//! `graph-tasks`, `background`, `autostart`. As duas pastas são
//! criadas se preciso; não use um vault nem uma configuração de verdade. A
//! faixa de baixo faz o papel da barra de status, que o shell ainda não abre às
//! vistas.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;
use jiff::{SignedDuration, ToSpan as _, Zoned};
use scriba_app::app;
use scriba_app::settings::{LanguageChoice, Settings, ThemeChoice};
use scriba_app::views::event_dialog::{Target, open_event_dialog};
use scriba_app::views::graph::GraphView;
use scriba_app::views::graph_model::{ColorBy, EdgeStyle, NodeKind};
use scriba_app::views::timers_panel::new_alarm_dialog;
use scriba_app::views::{self, Services, host};
use scriba_app::workspace::Workspace;
use scriba_core::time::Stamp;
use scriba_core::time::timelog::{Kind, RunningSession, Session, append_session, save_running};
use scriba_core::vault::VaultPath;

/// Um vault com tarefas em volta de hoje e algumas semanas de registro.
fn demo_vault(root: &Path) -> std::io::Result<()> {
    if root.join("Casa.md").exists() {
        return Ok(());
    }
    std::fs::create_dir_all(root.join("Trabalho"))?;
    let today = Zoned::now().date();
    let day = |offset: i64| {
        today
            .checked_add(offset.days())
            .unwrap_or(today)
            .to_string()
    };
    std::fs::write(
        root.join("Casa.md"),
        format!(
            "# Casa\n\n- [ ] Pagar a conta de luz [due:: {}] [priority:: high] #financas\n\
             - [ ] Regar as plantas [due:: {}] [repeat:: every 3 days]\n\
             - [ ] Marcar revisão do carro [scheduled:: {}]\n\
             - [ ] Organizar as fotos da viagem\n\
             - [x] Trocar a lâmpada da sala [completion:: {}]\n",
            day(-2),
            day(0),
            day(5),
            day(-1),
        ),
    )?;
    std::fs::write(
        root.join("Trabalho").join("Relatório trimestral.md"),
        format!(
            "# Relatório\n\n- [ ] Levantar os números de vendas [id:: vendas] [due:: {}] [priority:: highest] #docs\n\
             - [ ] Escrever a análise [id:: analise] [dependsOn:: vendas] [due:: {}] #docs\n\
             - [ ] Revisar com a equipe [dependsOn:: analise] [start:: {}]\n",
            day(0),
            day(3),
            day(4),
        ),
    )?;
    let now = Zoned::now();
    for (back, hours, task, note) in [
        (1, 2.5, "vendas", "Trabalho/Relatório trimestral.md"),
        (2, 1.0, "analise", "Trabalho/Relatório trimestral.md"),
        (3, 0.75, "casa", "Casa.md"),
        (8, 4.0, "vendas", "Trabalho/Relatório trimestral.md"),
        (15, 3.0, "analise", "Trabalho/Relatório trimestral.md"),
        (23, 5.5, "vendas", "Trabalho/Relatório trimestral.md"),
        (37, 2.0, "casa", "Casa.md"),
        (51, 6.0, "vendas", "Trabalho/Relatório trimestral.md"),
        (70, 3.5, "analise", "Trabalho/Relatório trimestral.md"),
    ] {
        let start = now
            .checked_sub(SignedDuration::from_hours(24 * back))
            .unwrap_or_else(|_| now.clone());
        let end = start
            .checked_add(SignedDuration::from_secs((hours * 3600.0) as i64))
            .unwrap_or_else(|_| start.clone());
        let mut session = Session::new(Stamp::from_zoned(&start), Stamp::from_zoned(&end));
        session.task = Some(task.into());
        session.note = Some(note.into());
        session.kind = Kind::Stopwatch;
        append_session(root, &session).map_err(std::io::Error::other)?;
    }
    Ok(())
}

/// Notas ligadas entre si e tarefas com dependências, para o grafo.
fn demo_graph(root: &Path) -> std::io::Result<()> {
    if root.join("Índice.md").exists() {
        return Ok(());
    }
    let topics = [
        (
            "Estudos",
            "Rust",
            ["Posse", "Empréstimos", "Traços", "Async", "Macros"],
        ),
        (
            "Estudos",
            "Redes",
            ["TCP", "DNS", "HTTP", "TLS", "Roteamento"],
        ),
        (
            "Projetos",
            "Casa nova",
            ["Planta", "Orçamento", "Fornecedores", "Pintura", "Mudança"],
        ),
        (
            "Projetos",
            "Scriba",
            ["Editor", "Grafo", "Calendário", "Tarefas", "Sincronia"],
        ),
        (
            "Pessoal",
            "Viagem",
            ["Roteiro", "Passagens", "Hotel", "Mala", "Seguro"],
        ),
    ];
    let mut index = String::from(
        "# Índice

",
    );
    for (t, (folder, hub, leaves)) in topics.iter().enumerate() {
        std::fs::create_dir_all(root.join(folder))?;
        index.push_str(&format!(
            "- [[{hub}]]
"
        ));
        let mut body = format!(
            "# {hub}

#mapa

"
        );
        for (i, leaf) in leaves.iter().enumerate() {
            body.push_str(&format!(
                "- [[{leaf}]]
"
            ));
            let next = leaves[(i + 1) % leaves.len()];
            let mut note = format!(
                "# {leaf}

"
            );
            if i % 2 == 0 {
                note.push_str(&format!(
                    "Ver [[{next}]].
"
                ));
            }
            if i == 3 {
                // Ponte para outro assunto, e uma nota que não existe.
                note.push_str(&format!(
                    "[[{}]] e [[Ideias soltas]]
",
                    topics[(t + 1) % topics.len()].1
                ));
            }
            std::fs::write(root.join(folder).join(format!("{leaf}.md")), note)?;
        }
        std::fs::write(root.join(folder).join(format!("{hub}.md")), body)?;
    }
    std::fs::write(root.join("Índice.md"), index)?;
    std::fs::write(
        root.join("Rascunho.md"),
        "sem ligações
",
    )?;
    std::fs::write(
        root.join("Projetos").join("Lançamento.md"),
        concat!(
            "# Lançamento\n\n",
            "- [ ] Publicar [dependsOn:: rev, site]\n",
            "- [ ] Revisar texto [id:: rev] [dependsOn:: draft]\n",
            "- [x] Escrever rascunho [id:: draft]\n",
            "- [ ] Site [id:: site]\n",
            "  - [ ] Página inicial\n",
            "  - [ ] Página de preços\n",
            "- [ ] Ovo [id:: ovo] [dependsOn:: galinha]\n",
            "- [ ] Galinha [id:: galinha] [dependsOn:: ovo]\n",
        ),
    )
}

/// Eventos em volta de hoje, com sobreposição, dia inteiro e repetição.
fn demo_events(root: &Path) -> std::io::Result<()> {
    let folder = root.join("Eventos");
    if folder.join("Planejamento da semana.md").exists() {
        return Ok(());
    }
    std::fs::create_dir_all(&folder)?;
    let today = Zoned::now().date();
    let day = |offset: i64| today.checked_add(offset.days()).unwrap_or(today);
    let monday = day(-i64::from(today.weekday().to_monday_zero_offset()));
    let write = |name: &str, header: String| {
        std::fs::write(
            folder.join(format!("{name}.md")),
            format!(
                "---
type: event
{header}
---
"
            ),
        )
    };
    write(
        "Planejamento da semana",
        format!(
            "start: {monday}T09:00
end: {monday}T10:00
repeat: weekly"
        ),
    )?;
    write(
        "Revisão do sprint",
        format!(
            "start: {today}T10:00
end: {today}T11:30"
        ),
    )?;
    write(
        "Ligação com o cliente",
        format!(
            "start: {today}T10:30
end: {today}T11:00"
        ),
    )?;
    write(
        "Dentista",
        format!(
            "start: {}T14:00
end: {}T15:30",
            day(1),
            day(1)
        ),
    )?;
    write(
        "Viagem a Curitiba",
        format!(
            "start: {}
end: {}",
            day(2),
            day(4)
        ),
    )?;
    write(
        "Aula de natação",
        format!(
            "start: {}T07:30
end: {}T08:30
repeat: every 2 days",
            day(-6),
            day(-6)
        ),
    )
}

/// Uma contagem de tempo que ficou aberta, como depois de uma queda.
fn left_running(root: &Path) -> std::io::Result<()> {
    let start = Zoned::now()
        .checked_sub(SignedDuration::from_hours(3))
        .unwrap_or_else(|_| Zoned::now());
    let alive = start
        .checked_add(SignedDuration::from_mins(50))
        .unwrap_or_else(|_| start.clone());
    let mut running = RunningSession::start(Stamp::from_zoned(&start), Some("vendas".into()));
    running.last_alive = Stamp::from_zoned(&alive);
    save_running(root, &running).map_err(std::io::Error::other)
}

/// Um alarme para o minuto atual, que vence assim que o vault é lido.
fn due_alarm(root: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(root.join("Eventos"))?;
    let at = Zoned::now().strftime("%Y-%m-%d %H:%M").to_string();
    std::fs::write(
        root.join("Eventos").join("Tomar o remédio.md"),
        format!("---\ntype: alarm\nstart: {at}\n---\n"),
    )
}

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
        "report" => open(views::REPORT_VIEW, cx),
        "calendar" => open(views::CALENDAR_VIEW, cx),
        "week" => {
            open(views::CALENDAR_VIEW, cx);
            pause(cx, 400).await;
            press(window, "w", cx);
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
        "graph" => open(views::GRAPH_VIEW, cx),
        "graph-color" | "graph-tags" => {
            open(views::GRAPH_VIEW, cx);
            pause(cx, 600).await;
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
                    let _ = window.update(cx, |_, window, cx| {
                        window.draw(cx).clear(cx);
                        let away = MouseMoveEvent {
                            position: point(px(400.), px(300.)),
                            pressed_button: None,
                            modifiers: Modifiers::none(),
                        };
                        window.dispatch_event(PlatformInput::MouseMove(away), cx);
                    });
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
        "alarm-dialog" => {
            let _ = window.update(cx, |_, window, cx| {
                new_alarm_dialog("Regar as plantas".into(), None, window, cx);
            });
        }
        "timers" => {
            open(views::TIMERS_VIEW, cx);
            cx.update(|cx| {
                let timers = cx.global::<Services>().timers.clone();
                timers.update(cx, |timers, cx| {
                    let note = Some("Trabalho/Relatório trimestral.md".to_owned());
                    timers.set_task(Some("vendas".into()), note, cx);
                    timers.start(cx);
                    timers.add_countdown(8 * 60, Some("Chá".into()), cx);
                    timers.toggle_stopwatch(cx);
                });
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
            "timers" => due_alarm(&vault),
            "unfinished" => left_running(&vault),
            graph if graph.starts_with("graph") => demo_graph(&vault),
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
            app::init(cx, settings, Some(config));
            // Identidade própria, para não se misturar com a do aplicativo.
            cx.set_app_identity("app.scriba.Example", "Scriba (exemplo)");
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1180.), px(740.)),
                    cx,
                ))),
                ..gpui_kit::component::TitleBar::window_options()
            };
            let opened = gpui_kit::open_window(options, cx, move |window, cx| {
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
