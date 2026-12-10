//! A janela de verdade com um vault de demonstração, para ver as vistas de
//! tarefas, tempo, pomodoro e alarmes e os efeitos no sistema.
//!
//! ```text
//! cargo run -p scriba-app --example views -- PASTA_DO_VAULT PASTA_DE_CONFIG \
//!     CENA [--light] [--seconds N]
//! ```
//!
//! Cenas: `tasks`, `report`, `timers`, `hide`, `autostart`. As duas pastas são
//! criadas se preciso; não use um vault nem uma configuração de verdade. A
//! faixa de baixo faz o papel da barra de status, que o shell ainda não abre às
//! vistas.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use jiff::{SignedDuration, ToSpan as _, Zoned};
use scriba_app::app;
use scriba_app::settings::{LanguageChoice, Settings, ThemeChoice};
use scriba_app::views::{self, Services, host};
use scriba_app::workspace::Workspace;
use scriba_core::time::Stamp;
use scriba_core::time::timelog::{Kind, Session, append_session};

struct Frame {
    workspace: Entity<Workspace>,
    _subscriptions: Vec<Subscription>,
}

impl Render for Frame {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = host::render_status_items(window, cx);
        v_flex()
            .size_full()
            .child(div().flex_1().min_h_0().child(self.workspace.clone()))
            .child(
                h_flex()
                    .h(px(28.))
                    .flex_shrink_0()
                    .gap_4()
                    .px_3()
                    .items_center()
                    .border_t_1()
                    .border_color(cx.theme().border)
                    .bg(cx.theme().background)
                    .children(status),
            )
    }
}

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

async fn play(
    scene: String,
    window: AnyWindowHandle,
    workspace: Entity<Workspace>,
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
        // Fecha a janela como o botão faria, confere que sumiu e a traz de
        // volta como o shell faz numa segunda execução.
        "hide" => {
            let _ = window.update(cx, |_, window, cx| {
                println!("antes: ativa={}", window.is_window_active());
                let hidden = host::effects(cx).hide_window(window);
                println!("escondida={hidden}");
            });
            pause(cx, 2500).await;
            let _ = window.update(cx, |_, window, cx| {
                cx.activate(true);
                window.activate_window();
            });
            println!("reativada como o shell faz");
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
    let prepared = demo_vault(&vault)
        .and_then(|()| std::fs::create_dir_all(&config))
        .and_then(|()| match scene.as_str() {
            "timers" => due_alarm(&vault),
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
            let mut settings = Settings::default();
            settings.appearance.theme = if light {
                ThemeChoice::Light
            } else {
                ThemeChoice::Dark
            };
            settings.appearance.language = LanguageChoice::PtBr;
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
                let workspace = cx.new(|cx| Workspace::new(window, cx));
                cx.new(|cx| {
                    let services = cx.global::<Services>().clone();
                    Frame {
                        workspace,
                        _subscriptions: vec![
                            cx.observe(&services.tracker, |_, _, cx| cx.notify()),
                            cx.observe(&services.timers, |_, _, cx| cx.notify()),
                            cx.observe(&services.alarms, |_, _, cx| cx.notify()),
                        ],
                    }
                })
            });
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_secs(seconds))
                    .await;
                cx.update(|cx| cx.quit());
            })
            .detach();
            cx.spawn(async move |cx| {
                let (window, frame) = match opened.await {
                    Ok(opened) => opened,
                    Err(error) => {
                        eprintln!("não foi possível abrir a janela: {error}");
                        cx.update(|cx| cx.quit());
                        return;
                    }
                };
                let workspace = cx.update(|cx| frame.read(cx).workspace.clone());
                let target: &Path = &vault;
                let _ = window.update(cx, |_, window, cx| {
                    cx.activate(true);
                    workspace.update(cx, |workspace, cx| {
                        workspace.open_external(target, window, cx);
                    });
                });
                play(scene, window, workspace, cx).await;
            })
            .detach();
        });
}
