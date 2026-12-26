use gpui_kit::assets::IconName;
use scriba_app::plugins::{BASE, Plugin, Registrar, listed, needed_by, turn_off, turn_on};
use scriba_app::settings::bars::Bar;
use scriba_app::views::PLUGINS as ALL_PLUGINS;
use scriba_app::views::export::html_to;
use scriba_app::workspace::file_kinds::file_kinds;
use scriba_app::workspace::panels::{ViewSpec, register_view};
use scriba_plugin_bases::{BaseBlocks, BaseView};
use scriba_plugin_notes::query_blocks::QueryBlocks;

use super::bars::{choose, right_click};
use super::disabled_file::{click, press_enter};
use super::*;

/// Os botões do trilho com tudo ligado, de cima para baixo.
const RAIL: [&str; 9] = [
    "rail-files",
    "rail-search",
    "rail-tags",
    "rail-tasks",
    "rail-calendar",
    "rail-graph",
    "rail-report",
    "rail-pomodoro",
    "rail-settings",
];

pub(super) fn with_plugin_off(id: &str) -> Settings {
    Settings {
        plugins: [(id.to_owned(), false)].into(),
        ..Settings::default()
    }
}

/// Os botões que aparecem, de cima para baixo.
fn rail(cx: &mut VisualTestContext) -> Vec<&'static str> {
    let mut shown: Vec<(f32, &str)> = RAIL
        .into_iter()
        .filter_map(|name| Some((f32::from(cx.debug_bounds(name)?.origin.y), name)))
        .collect();
    shown.sort_by(|a, b| a.0.total_cmp(&b.0));
    shown.into_iter().map(|(_, name)| name).collect()
}

#[gpui_kit::test]
fn a_view_of_a_plugin_that_is_off_at_start_is_not_there(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, with_plugin_off("search"), dir.path());
    let without: Vec<&str> = RAIL.into_iter().filter(|b| *b != "rail-search").collect();
    assert_eq!(rail(cx), without);
}

#[gpui_kit::test]
fn an_unknown_plugin_in_the_settings_changes_nothing(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, with_plugin_off("nada"), dir.path());
    assert_eq!(rail(cx), RAIL);
}

#[gpui_kit::test]
fn a_plugin_that_is_off_at_start_brings_nothing(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, with_plugin_off("search"), dir.path());
    assert!(cx.debug_bounds("rail-search").is_none());
    let ids: Vec<&str> = cx.update(|_, cx| {
        let registry = &cx.global::<Commands>().registry;
        assert!(registry.get("view.search").is_none());
        registry.iter().map(|command| command.id).collect()
    });
    let without: Vec<&str> = commands::ORDER
        .into_iter()
        .filter(|id| *id != "view.search")
        .collect();
    assert_eq!(ids, without);
}

#[gpui_kit::test]
fn the_shortcut_of_a_plugin_that_is_off_is_free_and_remembered(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let mut settings = with_plugin_off("search");
    settings
        .keybindings
        .insert("view.search".to_owned(), "ctrl-w".to_owned());
    let (shell, cx) = open(cx, settings, dir.path());
    cx.update(|_, cx| {
        let keymap = &cx.global::<Commands>().keymap;
        assert_eq!(keymap.keys_for("tab.close"), Some("ctrl-w"));
        assert_eq!(keymap.rejected, []);
        let kept = app::settings(cx).keybindings.get("view.search");
        assert_eq!(kept.map(String::as_str), Some("ctrl-w"));
    });
    open_note(&shell, cx, "a.md");
    keys(cx, "ctrl-w");
    assert_eq!(tabs(&shell, cx), Vec::<String>::new());
}

#[gpui_kit::test]
fn a_base_file_opens_a_notice_without_its_plugin(cx: &mut TestAppContext) {
    const BASE: &str = "views:\n  - type: table\n";
    let dir = vault(&[("x.base", BASE)]);
    let (shell, cx) = open(cx, with_plugin_off("bases"), dir.path());
    let tree = shell.read_with(cx, |shell, cx| shell.vault().read(cx).notes());
    assert_eq!(tree, [vault_path("x.base")]);
    let icon = cx.update(|_, cx| file_kinds(cx).icon(&vault_path("x.base")));
    assert!(icon == IconName::File);

    open_note(&shell, cx, "x.base");
    assert!(cx.debug_bounds("disabled-file").is_some());
    shell.read_with(cx, |shell, cx| {
        assert_eq!(shell.mode(cx), NoteMode::Source);
        assert!(shell.active_custom::<BaseView>().is_none());
        assert!(shell.active_editor(cx).is_none());
    });

    click(cx, "disabled-file-show-text");
    assert!(cx.debug_bounds("disabled-file").is_none());
    shell.read_with(cx, |shell, cx| {
        assert_eq!(shell.active_text(), Some(BASE));
        assert!(shell.active_editor(cx).is_some());
    });
    on_shell(&shell, cx, |shell, window, cx| {
        shell.close_active_tab(window, cx)
    });
    assert_eq!(content(&dir, "x.base"), BASE);
}

#[gpui_kit::test]
fn blocks_of_a_plugin_that_is_off_are_code(cx: &mut TestAppContext) {
    let note = "```query\ntag:#x\n```\n\n```base\nviews: []\n```\n";
    let dir = vault(&[("nota.md", note), ("a.md", "um #x\n")]);
    let mut settings = with_plugin_off("search");
    settings.plugins.insert("bases".to_owned(), false);
    let (shell, cx) = open(cx, settings, dir.path());
    open_note(&shell, cx, "nota.md");
    let out = tempfile::tempdir().unwrap();
    let dest = out.path().join("nota.html");
    let path = vault_path("nota.md");
    let result = shell.read_with(cx, |shell, cx| {
        assert!(shell.block_host::<QueryBlocks>().is_none());
        assert!(shell.block_host::<BaseBlocks>().is_none());
        html_to(shell, &path, &dest, cx)
    });
    assert!(result.is_ok());
    let html = std::fs::read_to_string(&dest).unwrap();
    assert!(
        html.contains("<pre><code class=\"language-query\">tag:#x"),
        "{html}"
    );
    assert!(
        html.contains("<pre><code class=\"language-base\">views: []"),
        "{html}"
    );
}

#[gpui_kit::test]
fn the_right_panel_shows_what_is_left(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let mut settings = with_plugin_off("outline");
    for id in ["backlinks", "outgoing"] {
        settings.plugins.insert(id.to_owned(), false);
    }
    let (shell, cx) = open(cx, settings, dir.path());
    open_note(&shell, cx, "a.md");
    on_shell(&shell, cx, |shell, _, cx| {
        if shell.right_open() {
            shell.toggle_right_sidebar(cx);
        }
        shell.toggle_right_sidebar(cx);
    });
    assert_eq!(
        cx.update(|_, cx| shell.read(cx).open_right_view()),
        Some("pomodoro")
    );
    assert!(cx.debug_bounds("right-pomodoro").is_some());
    assert!(cx.debug_bounds("right-outline").is_none());
}

#[gpui_kit::test]
fn hiding_an_icon_keeps_the_place_of_a_plugin_that_is_off(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, with_plugin_off("search"), dir.path());
    right_click(cx, "rail-tasks");
    // No menu: arquivos, tags, tarefas.
    choose(cx, 2);
    assert!(cx.debug_bounds("rail-tasks").is_none());
    let saved = cx.update(|_, cx| app::settings(cx).ribbon.clone().expect("ribbon"));
    assert_eq!(saved[..3], ["files", "search", "tags"]);
    assert!(!saved.contains(&"tasks".to_owned()), "{saved:?}");
}

#[gpui_kit::test]
fn hiding_a_status_item_does_not_bring_reading_time(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "um dois\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    right_click(cx, "status-words-2");
    // No menu: salvo, workspace, indicadores, posição, palavras.
    choose(cx, 4);
    assert!(cx.debug_bounds("status-words-2").is_none());
    assert!(cx.debug_bounds("status-reading").is_none());
}

/// Liga ou desliga um plugin com a janela aberta.
pub(super) fn turn(cx: &mut VisualTestContext, id: &str, on: bool) {
    cx.update(|_, cx| {
        if on {
            turn_on(cx, id);
        } else {
            turn_off(cx, id);
        }
    });
    settle(cx);
}

fn search_keys(cx: &mut VisualTestContext) -> Option<String> {
    cx.update(|_, cx| {
        let keymap = &cx.global::<Commands>().keymap;
        keymap.keys_for("view.search").map(str::to_owned)
    })
}

#[gpui_kit::test]
fn turning_the_open_right_panel_off_shows_the_next_one(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "# x\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view("outline", window, cx)
    });
    turn(cx, "outline", false);
    assert_eq!(
        cx.update(|_, cx| shell.read(cx).open_right_view()),
        Some("backlinks")
    );
    assert!(cx.debug_bounds("right-outline").is_none());
    assert!(cx.debug_bounds("right-backlinks").is_some());
}

#[gpui_kit::test]
fn turning_search_off_and_on_frees_and_returns_its_panel(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    keys(cx, "ctrl-shift-f");
    assert_eq!(shell.read_with(cx, |shell, _| shell.left_view()), "search");

    turn(cx, "search", false);
    assert_eq!(shell.read_with(cx, |shell, _| shell.left_view()), "files");
    assert!(cx.debug_bounds("rail-search").is_none());
    assert_eq!(search_keys(cx), None);
    // O cursor estava no campo da busca: volta para a nota.
    type_text(cx, "z");
    let text = shell.read_with(cx, |shell, _| shell.active_text().map(str::to_owned));
    assert!(text.is_some_and(|text| text.contains('z')));

    turn(cx, "search", true);
    assert_eq!(rail(cx), RAIL);
    assert_eq!(search_keys(cx).as_deref(), Some("ctrl-shift-f"));
    let ids: Vec<&str> = cx.update(|_, cx| {
        let registry = &cx.global::<Commands>().registry;
        registry.iter().map(|command| command.id).collect()
    });
    assert_eq!(ids, commands::ORDER);
    keys(cx, "ctrl-shift-f");
    assert_eq!(shell.read_with(cx, |shell, _| shell.left_view()), "search");
}

#[gpui_kit::test]
fn the_note_keeps_the_focus_when_another_view_leaves(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "# x\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view("outline", window, cx)
    });
    turn(cx, "outline", false);
    type_text(cx, "z");
    let text = shell.read_with(cx, |shell, _| shell.active_text().map(str::to_owned));
    assert!(text.is_some_and(|text| text.contains('z')));
}

/// Uma vista de aba de um plugin só do teste: nenhum dos de hoje abre em aba.
struct Probe;

impl gpui_kit::Render for Probe {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        gpui_kit::div()
    }
}

#[gpui_kit::test]
fn a_view_tab_of_a_plugin_that_is_off_closes(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    cx.update(|_, cx| {
        register_view(
            &mut Registrar::new("probe", cx),
            ViewSpec {
                id: "probe",
                title_key: "view.graph",
                icon: IconName::File,
                placement: Placement::Main,
                rail: false,
                build: |_, _, cx| cx.new(|_| Probe).into(),
            },
        )
    });
    open_note(&shell, cx, "a.md");
    let note = shell.read_with(cx, |shell, _| shell.active_tab_id());
    on_shell(&shell, cx, |shell, window, cx| {
        shell.open_view("probe", window, cx)
    });
    let view = shell.read_with(cx, |shell, _| {
        shell.panel::<Probe>("probe").map(|view| view.downgrade())
    });

    turn(cx, "probe", false);
    assert_eq!(shell.read_with(cx, |shell, _| shell.active_tab_id()), note);
    assert!(view.expect("vista construída").upgrade().is_none());
    type_text(cx, "z");
    let text = shell.read_with(cx, |shell, _| shell.active_text().map(str::to_owned));
    assert!(text.is_some_and(|text| text.contains('z')));
}

/// Uma nota com um bloco de cada, fora do cursor; `outra.md` a cita.
const NOTE: &str =
    "# Nota\n\n```query\ntag:#x\n```\n\n```base\nviews:\n  - type: table\n```\n\nfim\n";
const OTHER: &str = "um #x sobre [[nota]]\n";
/// Sem quebra no fim: `ctrl-end` digita no nome da visão.
pub(super) const TABLE: &str = "views:\n  - type: table\n    name: A";

/// Cada plugin com o que traz: vistas, comandos e itens da barra de status.
type Brings = (
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    &'static [&'static str],
);
const PLUGINS: [Brings; 11] = [
    ("search", &["search"], &["view.search"], &[]),
    ("tags", &["tags"], &["view.tags"], &[]),
    ("outline", &["outline"], &["view.outline"], &[]),
    (
        "backlinks",
        &["backlinks"],
        &["view.backlinks"],
        &["backlinks"],
    ),
    ("outgoing", &["outgoing"], &["view.outgoing"], &[]),
    (
        "bases",
        &[],
        &["base.new", "base.toggle_source", "base.focus_table"],
        &[],
    ),
    ("tasks", &["tasks"], &["tasks.open"], &[]),
    ("graph", &["graph"], &["graph.open"], &[]),
    (
        "tracking",
        &["report"],
        &[
            "time.toggle",
            "report.open",
            "report.session_add",
            "report.session_close",
        ],
        &[],
    ),
    (
        "calendar",
        &["calendar"],
        &["calendar.open", "calendar.new"],
        &[],
    ),
    (
        "timers",
        &["pomodoro"],
        &[
            "pomodoro.open",
            "pomodoro.toggle",
            "alarm.new",
            "alarm.snooze5",
            "alarm.snooze10",
            "alarm.snooze15",
            "alarm.dismiss",
            "alarm.close_notice",
        ],
        &[],
    ),
];

/// O que a janela oferece agora, cada lista na ordem em que se mostra.
#[derive(Debug, PartialEq)]
struct Offered {
    commands: Vec<&'static str>,
    shortcuts: Vec<(&'static str, String)>,
    views: Vec<&'static str>,
    status: Vec<&'static str>,
}

fn offered(cx: &mut VisualTestContext) -> Offered {
    cx.update(|_, cx| {
        let shell = cx.global::<Commands>();
        let commands: Vec<&str> = shell.registry.iter().map(|command| command.id).collect();
        let shortcuts = commands
            .iter()
            .filter_map(|id| Some((*id, shell.keymap.keys_for(id)?.to_owned())))
            .collect();
        let places = [Placement::Left, Placement::Right, Placement::Main];
        Offered {
            shortcuts,
            commands,
            views: places
                .into_iter()
                .flat_map(|place| views(cx, place))
                .map(|spec| spec.id)
                .collect(),
            status: Bar::Status.shown(cx),
        }
    })
}

impl Offered {
    /// O que sobra sem o que o plugin traz.
    fn without(&self, views: &[&str], commands: &[&str], status: &[&str]) -> Offered {
        let keep = |all: &[&'static str], gone: &[&str]| {
            let left = all.iter().filter(|id| !gone.contains(id));
            left.copied().collect()
        };
        let shortcuts = self.shortcuts.iter();
        Offered {
            commands: keep(&self.commands, commands),
            shortcuts: shortcuts
                .filter(|(id, _)| !commands.contains(id))
                .cloned()
                .collect(),
            views: keep(&self.views, views),
            status: keep(&self.status, status),
        }
    }
}

pub(super) fn blocks_vault() -> TempDir {
    vault(&[("nota.md", NOTE), ("outra.md", OTHER), ("x.base", TABLE)])
}

/// Abre `x.base` e deixa `nota.md` à vista.
fn open_both(shell: &Shell, cx: &mut VisualTestContext) {
    open_note(shell, cx, "x.base");
    open_note(shell, cx, "nota.md");
}

pub(super) fn has_table_tab(shell: &Shell, cx: &mut VisualTestContext) -> bool {
    shell.read_with(cx, |shell, _| shell.active_custom::<BaseView>().is_some())
}

#[gpui_kit::test]
fn each_plugin_leaves_and_comes_back(cx: &mut TestAppContext) {
    // Com um bloco `tasks` e a tarefa que ele lista.
    let note = format!("{NOTE}\n```tasks\nnot done\n```\n\nfim\n");
    let other = format!("{OTHER}\n- [ ] tarefa\n");
    let files = [
        ("nota.md", &*note),
        ("outra.md", &*other),
        ("x.base", TABLE),
    ];
    let dir = vault(&files);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_both(&shell, cx);
    let start = offered(cx);
    for (id, views, commands, status) in PLUGINS {
        // Quem precisa dele sai junto, e não volta sozinho.
        let along = cx.update(|_, cx| needed_by(cx, id));
        turn(cx, id, false);
        let expected = along
            .iter()
            .fold(start.without(views, commands, status), |left, other| {
                let found = PLUGINS.iter().find(|(id, ..)| id == other);
                let (_, views, commands, status) = found.expect("na tabela");
                left.without(views, commands, status)
            });
        assert_ne!(expected, start, "{id}");
        assert_eq!(offered(cx), expected, "{id} desligado");
        let query = cx.debug_bounds("query-hit-0").is_some();
        assert_eq!(query, id != "search", "{id}");
        let tasks = cx.debug_bounds("query-task-0").is_some();
        assert_eq!(tasks, id != "tasks", "{id}");
        assert_eq!(
            cx.debug_bounds("base-block").is_some(),
            id != "bases",
            "{id}"
        );
        open_note(&shell, cx, "x.base");
        assert_eq!(has_table_tab(&shell, cx), id != "bases", "{id}");
        let notice = cx.debug_bounds("disabled-file").is_some();
        assert_eq!(notice, id == "bases", "{id}");
        open_note(&shell, cx, "nota.md");

        turn(cx, id, true);
        for other in along {
            turn(cx, other, true);
        }
        assert_eq!(offered(cx), start, "{id} religado");
        assert!(cx.debug_bounds("query-hit-0").is_some(), "{id}");
        assert!(cx.debug_bounds("base-block").is_some(), "{id}");
        assert!(cx.debug_bounds("query-task-0").is_some(), "{id}");
        assert_eq!(rail(cx), RAIL, "{id}");
    }
    for (path, text) in files {
        assert_eq!(content(&dir, path), text);
    }
}

#[gpui_kit::test]
fn turning_search_off_turns_its_blocks_into_code(cx: &mut TestAppContext) {
    let dir = blocks_vault();
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_both(&shell, cx);
    let host = shell.read_with(cx, |shell, _| {
        shell
            .block_host::<QueryBlocks>()
            .map(|host| host.downgrade())
    });
    assert!(cx.debug_bounds("query-hit-0").is_some());

    turn(cx, "search", false);
    assert!(cx.debug_bounds("query-hit-0").is_none());
    assert!(cx.debug_bounds("base-block").is_some());
    // Nenhum editor segura o hóspede que saiu.
    assert!(host.expect("blocos query").upgrade().is_none());

    turn(cx, "search", true);
    assert!(cx.debug_bounds("query-hit-0").is_some());
}

#[gpui_kit::test]
fn a_rebuilt_query_block_still_hides_excluded_folders(cx: &mut TestAppContext) {
    let dir = vault(&[("nota.md", NOTE), ("fora/a.md", OTHER)]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    let store = shell.read_with(cx, |shell, _| shell.store().clone());
    cx.update(|_, cx| {
        store.update(cx, |store, cx| {
            store.update_config(|config| config.excluded_folders = vec!["fora".into()], cx)
        })
    });
    open_note(&shell, cx, "nota.md");
    assert!(cx.debug_bounds("query-hit-0").is_none());

    turn(cx, "tags", false);
    assert!(cx.debug_bounds("query-hit-0").is_none());
}

#[gpui_kit::test]
fn turning_bases_off_keeps_unsaved_text(cx: &mut TestAppContext) {
    let dir = blocks_vault();
    let (shell, cx) = open(cx, manual_save(), dir.path());
    open_note(&shell, cx, "x.base");
    on_shell(&shell, cx, |shell, window, cx| {
        shell.toggle_file_source(window, cx)
    });
    keys(cx, "ctrl-end");
    type_text(cx, "B");
    let changed = format!("{TABLE}B");

    turn(cx, "bases", false);
    assert!(!has_table_tab(&shell, cx));
    assert!(cx.debug_bounds("disabled-file").is_some());
    // O foco que estava na tabela está no aviso: Tab leva ao texto.
    keys(cx, "tab");
    press_enter(cx);
    assert!(cx.debug_bounds("disabled-file").is_none());
    let text = shell.read_with(cx, |shell, _| shell.active_text().map(str::to_owned));
    assert_eq!(text.as_deref(), Some(changed.as_str()));
    assert_eq!(content(&dir, "x.base"), TABLE);
    // Continua por salvar: fechar pergunta.
    keys(cx, "ctrl-w");
    assert!(has_dialog(cx));
    keys(cx, "escape");

    turn(cx, "bases", true);
    let names = shell.read_with(cx, |shell, cx| {
        let table = shell.active_custom::<BaseView>();
        table.map(|table| table.read(cx).view_names().to_vec())
    });
    assert_eq!(names, Some(vec!["AB".to_owned()]));
    keys(cx, "ctrl-s");
    assert_eq!(content(&dir, "x.base"), changed);
}

#[gpui_kit::test]
fn a_window_opened_with_a_plugin_off_can_turn_it_on(cx: &mut TestAppContext) {
    let dir = blocks_vault();
    let (shell, cx) = open(cx, with_plugin_off("bases"), dir.path());
    open_both(&shell, cx);
    assert!(cx.debug_bounds("base-block").is_none());

    turn(cx, "bases", true);
    assert!(cx.debug_bounds("base-block").is_some());
    open_note(&shell, cx, "x.base");
    assert!(has_table_tab(&shell, cx));
    shell.read_with(cx, |shell, cx| assert!(shell.active_editor(cx).is_none()));
}

#[gpui_kit::test]
fn the_catalogue_lists_the_six(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    let ids: Vec<&str> = cx.update(|_, cx| listed(cx).into_iter().map(|(id, _)| id).collect());
    assert_eq!(
        ids,
        [
            "search",
            "tags",
            "backlinks",
            "outline",
            "outgoing",
            "bases"
        ]
    );
}

#[gpui_kit::test]
fn every_plugin_has_its_texts(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, cx) = open(cx, Settings::default(), dir.path());
    for (id, about) in cx.update(|_, cx| listed(cx)) {
        let own = ["title", "summary", "about", "off"].map(|part| format!("plugin.{id}.{part}"));
        let brought = about.brings.iter().map(|item| item.key.to_owned());
        for key in own.into_iter().chain(brought) {
            for lang in Lang::ALL {
                let text = t_in(lang, &key);
                assert!(!text.trim().is_empty() && text.as_ref() != key, "{key}");
            }
        }
    }
}

/// A página de atalhos diz de quem é o comando desligado, tenha cartão ou não.
#[gpui_kit::test]
fn every_plugin_has_a_title(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x\n")]);
    let (_shell, _) = open(cx, Settings::default(), dir.path());
    for plugin in ALL_PLUGINS.iter().filter(|plugin| plugin.id != BASE) {
        let key = format!("plugin.{}.title", plugin.id);
        for lang in Lang::ALL {
            assert_ne!(t_in(lang, &key).as_ref(), key);
        }
    }
}

/// Os que nunca ficam livres: estão num ciclo de `needs`, precisam de quem está
/// num, ou citam um plugin que não existe.
fn unresolved(needs: &[(&'static str, &[&str])]) -> Vec<&'static str> {
    let mut left = needs.to_vec();
    let mut ready: Vec<&str> = Vec::new();
    loop {
        let before = left.len();
        left.retain(|(id, needs)| {
            let free = needs.iter().all(|need| ready.contains(need));
            if free {
                ready.push(id);
            }
            !free
        });
        if left.len() == before {
            return left.into_iter().map(|(id, _)| id).collect();
        }
    }
}

#[test]
fn needs_name_real_plugins_and_have_no_cycle() {
    let real = ALL_PLUGINS.map(|plugin: Plugin| (plugin.id, plugin.needs));
    assert_eq!(unresolved(&real), Vec::<&str>::new());
    let cycle: [(&str, &[&str]); 3] = [("a", &["b"]), ("b", &["a"]), ("c", &[])];
    assert_eq!(unresolved(&cycle), ["a", "b"]);
}
