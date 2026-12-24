//! Mede o grafo num vault sintético, na janela de verdade.
//!
//! `cargo run --release -p scriba-app --example graph_bench -- VAULT CONFIG NOTAS`
//!
//! Gera o vault na primeira vez (cerca de duas ligações por nota, com algumas
//! notas muito citadas), imprime o tempo de montar o grafo e de assentar o
//! layout, o tempo até a vista ficar parada e o intervalo entre quadros ao
//! deslocar. Fecha sozinho.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::*;
use scriba_app::app;
use scriba_app::settings::Settings;
use scriba_app::views::GRAPH_VIEW;
use scriba_app::views::graph::{GraphView, PanLeft, PanRight, ZoomIn};
use scriba_app::views::graph_model::{Filter, notes_graph};
use scriba_app::workspace::Workspace;
use scriba_features::graph::{Layout, Params};

const FRAMES: usize = 180;

fn generate(root: &Path, count: usize) -> std::io::Result<()> {
    if root.join("pronto").exists() {
        return Ok(());
    }
    let mut seed = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below.max(1) as u64) as usize
    };
    let folders = 20;
    for folder in 0..folders {
        std::fs::create_dir_all(root.join(format!("pasta{folder:02}")))?;
    }
    // Quem já foi citado tem mais chance de ser citado de novo.
    let mut cited = vec![0usize];
    for note in 0..count {
        let mut text = format!("# Nota {note}\n\n#tema{}\n\n", note % 15);
        let links = match random(10) {
            0 => 0,
            1..=4 => 1,
            5..=7 => 2,
            _ => 4,
        };
        for _ in 0..links {
            let target = if random(2) == 0 {
                cited[random(cited.len())]
            } else {
                random(count)
            };
            cited.push(target);
            text.push_str(&format!("[[nota {target}]] "));
        }
        let folder = note % folders;
        std::fs::write(root.join(format!("pasta{folder:02}/nota {note}.md")), text)?;
    }
    std::fs::write(root.join("pronto"), "")
}

async fn pause(cx: &mut AsyncApp, millis: u64) {
    cx.background_executor()
        .timer(Duration::from_millis(millis))
        .await;
}

/// A cada quadro, desloca um pouco (indo e voltando) e anota o instante.
fn pan_frames(window: &mut Window, left: usize, times: Rc<RefCell<Vec<Instant>>>) {
    window.on_next_frame(move |window, cx| {
        times.borrow_mut().push(Instant::now());
        if left == 0 {
            return;
        }
        if (left / 15).is_multiple_of(2) {
            window.dispatch_action(Box::new(PanLeft), cx);
        } else {
            window.dispatch_action(Box::new(PanRight), cx);
        }
        pan_frames(window, left - 1, times);
    });
}

async fn measure_pan(
    label: &str,
    window: AnyWindowHandle,
    graph: &Entity<GraphView>,
    cx: &mut AsyncApp,
) {
    let times: Rc<RefCell<Vec<Instant>>> = Rc::default();
    let images = cx.update(|cx| graph.read(cx).images());
    let zoom = cx.update(|cx| graph.read(cx).camera().zoom);
    let shared = times.clone();
    let _ = window.update(cx, |_, window, _| pan_frames(window, FRAMES, shared));
    let started = Instant::now();
    while times.borrow().len() <= FRAMES && started.elapsed() < Duration::from_secs(60) {
        pause(cx, 100).await;
    }
    let times = times.borrow();
    let mut gaps: Vec<f64> = times
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).as_secs_f64() * 1000.)
        .collect();
    gaps.sort_by(f64::total_cmp);
    let total: f64 = gaps.iter().sum();
    let drawn = cx.update(|cx| graph.read(cx).images()) - images;
    let at = |q: f64| gaps.get((gaps.len() as f64 * q) as usize).copied();
    println!(
        "{label} (zoom {zoom:.2}): {} quadros, média {:.1} ms, p95 {:.1} ms, máx {:.1} ms; \
         {drawn} imagens novas ({:.0} ms cada)",
        gaps.len(),
        total / gaps.len().max(1) as f64,
        at(0.95).unwrap_or(0.),
        gaps.last().copied().unwrap_or(0.),
        total / drawn.max(1) as f64,
    );
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let (Some(vault), Some(config), Some(count)) = (
        arguments.next(),
        arguments.next(),
        arguments.next().and_then(|n| n.parse::<usize>().ok()),
    ) else {
        eprintln!("uso: graph_bench VAULT CONFIG NOTAS");
        return;
    };
    let (vault, config) = (PathBuf::from(vault), PathBuf::from(config));
    if let Err(error) = generate(&vault, count).and_then(|()| std::fs::create_dir_all(&config)) {
        eprintln!("não foi possível preparar o vault: {error}");
        return;
    }
    // Sem posições guardadas: o layout é medido do zero.
    let _ = std::fs::remove_dir_all(vault.join(".scriba").join("graph"));

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            app::init(cx, Settings::default(), Some(config));
            cx.set_app_identity("app.scriba.Example", "Scriba (exemplo)");
            let graph: Rc<RefCell<Option<Entity<GraphView>>>> = Rc::default();
            let slot = graph.clone();
            cx.observe_new::<GraphView>(move |_, _, cx| *slot.borrow_mut() = Some(cx.entity()))
                .detach();
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1400.), px(900.)),
                    cx,
                ))),
                ..gpui_kit::component::TitleBar::window_options()
            };
            let opened = gpui_kit::open_window(options, cx, move |window, cx| {
                cx.new(|cx| Workspace::new(window, cx))
            });
            cx.spawn(async move |cx| {
                let Ok((window, workspace)) = opened.await else {
                    cx.update(|cx| cx.quit());
                    return;
                };
                let started = Instant::now();
                let _ = window.update(cx, |_, window, cx| {
                    cx.activate(true);
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_external(&vault, window, cx);
                    });
                });
                let index = cx.update(|cx| workspace.read(cx).index().clone());
                while !cx.update(|cx| index.read(cx).is_ready())
                    && started.elapsed() < Duration::from_secs(120)
                {
                    pause(cx, 50).await;
                }
                println!("índice pronto em {:.2} s", started.elapsed().as_secs_f64());
                pause(cx, 1500).await;

                cx.update(|cx| {
                    let data = index.read(cx).data();
                    let filter = Filter {
                        ghosts: true,
                        properties: true,
                        ..Filter::default()
                    };
                    let start = Instant::now();
                    let graph = notes_graph(&data.links, &filter, None);
                    println!(
                        "grafo: {} nós, {} arestas, montado em {:.1} ms",
                        graph.nodes.len(),
                        graph.edges.len(),
                        start.elapsed().as_secs_f64() * 1000.
                    );
                    let edges: Vec<(usize, usize)> = graph
                        .edges
                        .iter()
                        .map(|edge| (edge.from as usize, edge.to as usize))
                        .collect();
                    let mut layout =
                        Layout::new(graph.nodes.len(), &edges, &[], &[], Params::default());
                    let start = Instant::now();
                    let mut steps = 0;
                    while layout.step() {
                        steps += 1;
                    }
                    println!(
                        "layout: {steps} passos em {:.2} s",
                        start.elapsed().as_secs_f64()
                    );
                });

                let started = Instant::now();
                let _ = window.update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_view(GRAPH_VIEW, window, cx);
                    });
                });
                pause(cx, 100).await;
                let Some(graph) = graph.borrow().clone() else {
                    cx.update(|cx| cx.quit());
                    return;
                };
                println!(
                    "primeiro quadro com a vista em até {:.0} ms",
                    started.elapsed().as_secs_f64() * 1000.
                );
                while !cx.update(|cx| graph.read(cx).is_idle())
                    && started.elapsed() < Duration::from_secs(120)
                {
                    pause(cx, 50).await;
                }
                println!("vista parada em {:.2} s", started.elapsed().as_secs_f64());
                pause(cx, 500).await;

                measure_pan("deslocando o grafo todo", window, &graph, cx).await;
                for _ in 0..30 {
                    if cx.update(|cx| graph.read(cx).camera().zoom) >= 1. {
                        break;
                    }
                    let _ = window.update(cx, |_, window, cx| {
                        window.dispatch_action(Box::new(ZoomIn), cx);
                    });
                    pause(cx, 50).await;
                }
                pause(cx, 1000).await;
                measure_pan("deslocando de perto, com rótulos", window, &graph, cx).await;
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
}
