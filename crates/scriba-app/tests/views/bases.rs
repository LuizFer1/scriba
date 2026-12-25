//! Arquivos `.base` abertos como tabela, sobre um vault temporário.

use super::*;
use scriba_app::views::base::BaseView;
use scriba_app::views::base::blocks::BaseBlocks;
use scriba_app::workspace::Workspace;

const DOC: &str = "filters:\n  and:\n    - file.inFolder(\"Projetos\")\nviews:\n  - type: table\n    name: Ativos\n    order:\n      - file.name\n      - status\n      - prazo\n      - horas\n";

const NOTES: [(&str, &str); 3] = [
    (
        "Projetos/alfa.md",
        "---\nstatus: ativo\nprazo: 2026-03-20\nhoras: 8\n---\n",
    ),
    ("Projetos/beta.md", "---\nstatus: parado\nhoras: 3\n---\n"),
    ("fora.md", "---\nstatus: ativo\n---\n"),
];

impl Harness<'_> {
    /// Abre `path` e devolve a vista da base.
    fn base(&mut self, path: &str) -> Entity<BaseView> {
        let file = self.vault.path().join(path);
        let shell = self.shell.clone();
        self.cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.open_external(&file, window, cx));
        });
        settle(self.cx);
        let shell = self.shell.clone();
        self.cx
            .read(|cx| shell.read(cx).active_custom::<BaseView>())
            .expect("aba de base")
    }

    fn close_tab(&mut self) {
        let shell = self.shell.clone();
        self.cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.close_active_tab(window, cx));
        });
        settle(self.cx);
    }
}

fn with_base(base: &str) -> Vec<(&str, &str)> {
    let mut notes = NOTES.to_vec();
    notes.push(("x.base", base));
    notes
}

#[gpui_kit::test]
fn the_document_example_opens_as_a_table_with_its_columns(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    h.cx.read(|cx| {
        let view = view.read(cx);
        assert_eq!(view.columns(cx), ["file.name", "status", "prazo", "horas"]);
        assert_eq!(
            view.rows(cx),
            [
                ["alfa", "ativo", "2026-03-20", "8"],
                ["beta", "parado", "", "3"]
            ]
        );
        assert_eq!(view.error(), None);
    });
}

#[gpui_kit::test]
fn a_malformed_base_shows_the_error_and_the_button_leads_to_the_text(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base("views: [\n"));
    let view = h.base("x.base");
    h.cx.read(|cx| {
        assert!(view.read(cx).error().is_some());
        assert!(!view.read(cx).shows_text());
    });
    h.click("base-error-source");
    h.cx.read(|cx| assert!(view.read(cx).shows_text()));
    let text =
        h.cx.read(|cx| h.shell.read(cx).active_text().map(str::to_owned));
    assert_eq!(text.as_deref(), Some("views: [\n"));
}

#[gpui_kit::test]
fn a_formula_filter_shows_an_error_in_place_of_the_rows(cx: &mut TestAppContext) {
    let base = "filters:\n  and:\n    - formula.x > 1\nviews:\n  - type: table\n    name: v\n";
    let mut h = open(cx, &with_base(base));
    let view = h.base("x.base");
    h.cx.read(|cx| {
        let view = view.read(cx);
        let expected = scriba_app::i18n::tf("base.error.unsupported", &[("text", "formula")]);
        assert_eq!(view.error(), Some(expected.as_ref()));
        assert!(view.rows(cx).is_empty());
    });
}

#[gpui_kit::test]
fn the_toggle_switches_between_table_and_text_and_the_file_is_untouched(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    let toggle = |h: &mut Harness| {
        let shell = h.shell.clone();
        h.cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.toggle_file_source(window, cx));
        });
        settle(h.cx);
    };
    toggle(&mut h);
    h.cx.read(|cx| assert!(view.read(cx).shows_text()));
    toggle(&mut h);
    h.cx.read(|cx| assert!(!view.read(cx).shows_text()));
    h.cx.update(|window, cx| view.update(cx, |view, cx| view.sort_descending(1, window, cx)));
    settle(h.cx);
    h.cx.read(|cx| assert_eq!(view.read(cx).rows(cx)[0][0], "beta"));
    h.close_tab();
    assert_eq!(h.read("x.base"), DOC);
}

#[gpui_kit::test]
fn changing_a_note_updates_the_table(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    std::fs::write(
        h.vault.path().join("Projetos/beta.md"),
        "---\nstatus: feito\nhoras: 3\n---\n",
    )
    .unwrap();
    h.sync("Projetos/beta.md");
    h.cx.read(|cx| assert_eq!(view.read(cx).rows(cx)[1][1], "feito"));
}

#[gpui_kit::test]
fn saving_a_note_in_a_tab_updates_the_table(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    let before = h.cx.read(|cx| view.read(cx).rows_rebuilt());
    let shell = h.shell.clone();
    let file = h.vault.path().join("Projetos/beta.md");
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&file, window, cx));
    });
    settle(h.cx);
    h.keys("ctrl-a");
    h.type_text("---\nstatus: feito\n---\n");
    h.cx.update(|window, cx| shell.update(cx, |shell, cx| shell.save_active(window, cx)));
    settle(h.cx);
    h.cx.read(|cx| {
        assert_eq!(view.read(cx).rows(cx)[1][1], "feito");
        assert_eq!(view.read(cx).rows_rebuilt(), before + 1);
    });
}

impl Harness<'_> {
    fn sync(&mut self, path: &str) {
        let shell = self.shell.clone();
        self.cx.update(|_, cx| {
            let index = shell.read(cx).index().clone();
            let path = scriba_core::vault::VaultPath::new(path).unwrap();
            let scope = scriba_app::workspace::index::Scope::Paths([path].into());
            index.update(cx, |index, cx| index.sync(scope, cx));
        });
        settle(self.cx);
    }

    /// Escreve na tela da base e espera a pausa da digitação.
    fn edit_base(&mut self, view: &Entity<BaseView>, text: &str) {
        let note = self
            .cx
            .read(|cx| view.read(cx).note().cloned().expect("arquivo .base"));
        self.cx
            .update(|_, cx| note.update(cx, |note, cx| note.set_text(text, cx)));
        self.cx
            .executor()
            .advance_clock(std::time::Duration::from_secs(1));
        settle(self.cx);
    }
}

#[gpui_kit::test]
fn a_change_rebuilds_only_the_row_of_the_changed_note(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    let before = h.cx.read(|cx| view.read(cx).rows_rebuilt());
    assert!(before >= 3);
    std::fs::write(h.vault.path().join("fora.md"), "---\nstatus: feito\n---\n").unwrap();
    h.sync("fora.md");
    h.cx.read(|cx| assert_eq!(view.read(cx).rows_rebuilt(), before + 1));
    std::fs::write(
        h.vault.path().join("Projetos/beta.md"),
        "---\nstatus: feito\n---\n",
    )
    .unwrap();
    h.sync("Projetos/beta.md");
    h.cx.read(|cx| {
        assert_eq!(view.read(cx).rows_rebuilt(), before + 2);
        assert_eq!(view.read(cx).rows(cx)[1][1], "feito");
    });
}

#[gpui_kit::test]
fn a_new_note_in_the_folder_appears(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    std::fs::write(
        h.vault.path().join("Projetos/gama.md"),
        "---\nstatus: novo\n---\n",
    )
    .unwrap();
    h.sync("Projetos/gama.md");
    h.cx.read(|cx| assert_eq!(view.read(cx).rows(cx).len(), 3));
}

#[gpui_kit::test]
fn editing_the_filter_in_the_text_changes_the_rows(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    h.edit_base(&view, &DOC.replace("Projetos", "fora"));
    h.cx.read(|cx| assert!(view.read(cx).rows(cx).is_empty()));
    h.edit_base(&view, DOC);
    h.cx.read(|cx| assert_eq!(view.read(cx).rows(cx).len(), 2));
}

#[gpui_kit::test]
fn a_late_result_of_an_old_revision_is_dropped(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    let stale = scriba_features::bases::ViewResult {
        columns: Vec::new(),
        rows: Vec::new(),
        drawn_as_table: true,
    };
    h.cx.update(|_, cx| {
        view.update(cx, |view, cx| view.finish(0, Ok(stale), cx));
    });
    h.cx.read(|cx| assert_eq!(view.read(cx).rows(cx).len(), 2));
}

fn sort_notes() -> Vec<(&'static str, &'static str)> {
    vec![
        ("Projetos/alfa.md", "---\nhoras: 3\n---\n"),
        ("Projetos/beta.md", "---\nhoras: 8\n---\n"),
        ("Projetos/gama.md", "---\nstatus: ativo\n---\n"),
        ("x.base", DOC),
    ]
}

fn names(h: &mut Harness, view: &Entity<BaseView>) -> Vec<String> {
    h.cx.read(|cx| {
        view.read(cx)
            .rows(cx)
            .into_iter()
            .map(|r| r[0].clone())
            .collect()
    })
}

#[gpui_kit::test]
fn sorting_by_hours_reverses_the_order_and_keeps_empties_last(cx: &mut TestAppContext) {
    let mut h = open(cx, &sort_notes());
    let view = h.base("x.base");
    assert_eq!(names(&mut h, &view), ["alfa", "beta", "gama"]);
    h.cx.update(|window, cx| view.update(cx, |view, cx| view.sort_descending(3, window, cx)));
    settle(h.cx);
    assert_eq!(names(&mut h, &view), ["beta", "alfa", "gama"]);
}

#[gpui_kit::test]
fn reopening_the_tab_restores_the_file_order_and_the_file_is_untouched(cx: &mut TestAppContext) {
    let mut h = open(cx, &sort_notes());
    let view = h.base("x.base");
    h.cx.update(|window, cx| view.update(cx, |view, cx| view.sort_descending(3, window, cx)));
    settle(h.cx);
    h.close_tab();
    assert_eq!(h.read("x.base"), DOC);
    let view = h.base("x.base");
    assert_eq!(names(&mut h, &view), ["alfa", "beta", "gama"]);
    assert_eq!(h.read("x.base"), DOC);
}

const TWO_VIEWS: &str = "views:\n  - type: table\n    name: Todas\n    order:\n      - file.name\n  - type: cards\n    name: Fora\n    filters:\n      and:\n        - file.inFolder(\"Projetos\")\n    order:\n      - file.name\n";

#[gpui_kit::test]
fn choosing_the_second_view_swaps_the_rows_and_cards_show_the_notice(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(TWO_VIEWS));
    let view = h.base("x.base");
    h.cx.read(|cx| {
        let view = view.read(cx);
        assert_eq!(view.view_names(), ["Todas", "Fora"]);
        assert_eq!(view.rows(cx).len(), 3);
        assert_eq!(view.notice(), None);
    });
    h.click("base-view-1");
    h.cx.read(|cx| {
        let view = view.read(cx);
        assert_eq!(view.rows(cx), [["alfa"], ["beta"]]);
        let notice = view.notice().expect("aviso");
        assert_eq!(notice, scriba_app::i18n::t("base.drawn_as_table"));
    });
}

const ACTIVE_ONLY: &str = "filters:\n  and:\n    - status == \"ativo\"\nviews:\n  - type: table\n    name: Ativos\n    order:\n      - file.name\n      - status\n";

impl Harness<'_> {
    /// Abre o campo da célula e digita `text` no lugar do que havia.
    fn edit_cell(&mut self, view: &Entity<BaseView>, row: usize, col: usize, text: &str) {
        self.cx.update(|window, cx| {
            view.update(cx, |view, cx| view.begin_edit(row, col, window, cx));
        });
        settle(self.cx);
        if self.cx.read(|cx| view.read(cx).is_editing()) {
            self.keys("ctrl-a");
            self.type_text(text);
        }
    }
}

#[gpui_kit::test]
fn editing_status_changes_only_that_line_of_the_right_note(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    h.edit_cell(&view, 1, 1, "feito");
    h.keys("enter");
    assert_eq!(
        h.read("Projetos/beta.md"),
        "---\nstatus: feito\nhoras: 3\n---\n"
    );
    assert_eq!(h.read("Projetos/alfa.md"), NOTES[0].1);
    assert_eq!(h.read("fora.md"), NOTES[2].1);
    assert_eq!(h.read("x.base"), DOC);
    h.cx.read(|cx| assert!(!view.read(cx).is_editing()));
}

#[gpui_kit::test]
fn escape_cancels_and_writes_nothing(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    h.edit_cell(&view, 1, 1, "feito");
    h.keys("escape");
    h.cx.read(|cx| assert!(!view.read(cx).is_editing()));
    assert_eq!(h.read("Projetos/beta.md"), NOTES[1].1);
}

#[gpui_kit::test]
fn file_columns_do_not_open_the_field(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    h.edit_cell(&view, 0, 0, "outro");
    h.cx.read(|cx| assert!(!view.read(cx).is_editing()));
}

#[gpui_kit::test]
fn an_edited_row_leaves_the_filtered_view(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(ACTIVE_ONLY));
    let view = h.base("x.base");
    h.cx.read(|cx| {
        assert_eq!(
            view.read(cx).rows(cx),
            [["alfa", "ativo"], ["fora", "ativo"]]
        )
    });
    h.edit_cell(&view, 0, 1, "feito");
    h.keys("enter");
    h.cx.read(|cx| assert_eq!(view.read(cx).rows(cx), [["fora", "ativo"]]));
}

#[gpui_kit::test]
fn an_open_modified_note_takes_the_edit_in_its_buffer_and_undo_reverts(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    let shell = h.shell.clone();
    let file = h.vault.path().join("Projetos/beta.md");
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&file, window, cx));
    });
    settle(h.cx);
    h.keys("ctrl-a");
    h.type_text("---\nstatus: parado\nhoras: 3\n---\nrascunho\n");
    let base_file = h.vault.path().join("x.base");
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&base_file, window, cx));
    });
    settle(h.cx);
    h.edit_cell(&view, 1, 1, "feito");
    h.keys("enter");
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&file, window, cx));
    });
    settle(h.cx);
    let text = |h: &mut Harness| {
        h.cx.read(|cx| h.shell.read(cx).active_text().map(str::to_owned))
    };
    assert_eq!(
        text(&mut h).as_deref(),
        Some("---\nstatus: feito\nhoras: 3\n---\nrascunho\n")
    );
    h.keys("ctrl-z");
    assert_eq!(
        text(&mut h).as_deref(),
        Some("---\nstatus: parado\nhoras: 3\n---\nrascunho\n")
    );
}

#[gpui_kit::test]
fn enter_on_a_selected_cell_opens_the_field_again_after_an_edit(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    h.cx.update(|_, cx| view.update(cx, |view, cx| view.select_cell(1, 1, cx)));
    h.edit_cell(&view, 1, 1, "feito");
    h.keys("enter");
    h.cx.read(|cx| assert!(!view.read(cx).is_editing()));
    h.keys("enter");
    h.cx.read(|cx| assert!(view.read(cx).is_editing()));
    h.keys("escape");
    h.keys("enter");
    h.cx.read(|cx| assert!(view.read(cx).is_editing()));
}

#[gpui_kit::test]
fn a_datetime_cell_shows_the_time_and_unchanged_does_not_write(cx: &mut TestAppContext) {
    let doc =
        "views:\n  - type: table\n    name: T\n    order:\n      - file.name\n      - quando\n";
    let notes = [("a.md", "---\nquando: 2026-01-01T10:00:30\n---\n")];
    let mut files = vec![("x.base", doc)];
    files.extend(notes);
    let mut h = open(cx, &files);
    let view = h.base("x.base");
    h.cx.update(|window, cx| {
        view.update(cx, |view, cx| view.begin_edit(0, 1, window, cx));
    });
    settle(h.cx);
    h.cx.read(|cx| assert!(view.read(cx).is_editing()));
    h.keys("enter");
    h.cx.read(|cx| assert!(!view.read(cx).is_editing()));
    assert_eq!(h.read("a.md"), notes[0].1);
}

#[gpui_kit::test]
fn a_datetime_cell_changes_the_time_and_keeps_the_date(cx: &mut TestAppContext) {
    let doc =
        "views:\n  - type: table\n    name: T\n    order:\n      - file.name\n      - quando\n";
    let mut h = open(
        cx,
        &[
            ("x.base", doc),
            ("a.md", "---\nquando: 2026-01-01T10:00\n---\n"),
        ],
    );
    let view = h.base("x.base");
    h.edit_cell(&view, 0, 1, "11:30");
    h.keys("enter");
    assert_eq!(h.read("a.md"), "---\nquando: 2026-01-01T11:30\n---\n");
}

#[gpui_kit::test]
fn leaving_the_bar_closes_the_edit_of_a_date_cell(cx: &mut TestAppContext) {
    let doc =
        "views:\n  - type: table\n    name: T\n    order:\n      - file.name\n      - quando\n";
    let notes = "---\nquando: 2026-01-01\n---\n";
    let mut h = open(cx, &[("x.base", doc), ("a.md", notes)]);
    let view = h.base("x.base");
    h.cx.update(|window, _| window.activate_window());
    settle(h.cx);
    h.cx.update(|window, cx| {
        view.update(cx, |view, cx| view.begin_edit(0, 1, window, cx));
    });
    settle(h.cx);
    h.cx.read(|cx| assert!(view.read(cx).is_editing()));
    h.cx.update(|window, cx| {
        let other = cx.focus_handle();
        window.focus(&other, cx);
        view.update(cx, |_, cx| cx.notify());
    });
    settle(h.cx);
    h.cx.read(|cx| assert!(!view.read(cx).is_editing()));
    assert_eq!(h.read("a.md"), notes);
}

const WITH_SUMMARY: &str = "views:\n  - type: table\n    name: Ativos\n    order:\n      - file.name\n      - horas\n    summaries:\n      horas: Sum\n";

#[gpui_kit::test]
fn the_hours_column_shows_the_sum_and_the_menu_choice_swaps_it_without_touching_the_file(
    cx: &mut TestAppContext,
) {
    let mut h = open(cx, &with_base(WITH_SUMMARY));
    let view = h.base("x.base");
    h.cx.read(|cx| assert_eq!(view.read(cx).summaries(cx), ["", "11"]));
    h.cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.choose_summary(1, Some(scriba_features::bases::SummaryKind::Average), cx)
        })
    });
    h.cx.read(|cx| assert_eq!(view.read(cx).summaries(cx), ["", "5.50"]));
    assert_eq!(h.read("x.base"), WITH_SUMMARY);
}

#[gpui_kit::test]
fn editing_an_hours_cell_updates_the_sum(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(WITH_SUMMARY));
    let view = h.base("x.base");
    h.edit_cell(&view, 1, 1, "10");
    h.keys("enter");
    settle(h.cx);
    h.cx.read(|cx| assert_eq!(view.read(cx).summaries(cx), ["", "18"]));
}

#[gpui_kit::test]
fn a_menu_choice_survives_an_edit_and_none_removes_the_declared_summary(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(WITH_SUMMARY));
    let view = h.base("x.base");
    h.cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.choose_summary(1, Some(scriba_features::bases::SummaryKind::Average), cx)
        })
    });
    h.edit_cell(&view, 1, 1, "10");
    h.keys("enter");
    settle(h.cx);
    h.cx.read(|cx| assert_eq!(view.read(cx).summaries(cx), ["", "9"]));
    h.cx.update(|_, cx| view.update(cx, |view, cx| view.choose_summary(1, None, cx)));
    h.cx.read(|cx| assert_eq!(view.read(cx).summaries(cx), ["", ""]));
}

fn note_with_block() -> String {
    format!("Texto antes.\n\n```base\n{DOC}```\n\nTexto depois.\n")
}

fn base_blocks(shell: &Workspace) -> Entity<BaseBlocks> {
    shell.block_host::<BaseBlocks>().expect("blocos base")
}

impl Harness<'_> {
    /// Abre `path` e devolve a tabela do bloco `base` da nota, com a aba dela.
    fn block(&mut self, path: &str) -> (u64, Entity<BaseView>) {
        let file = self.vault.path().join(path);
        let shell = self.shell.clone();
        self.cx.update(|window, cx| {
            shell.update(cx, |shell, cx| shell.open_external(&file, window, cx));
        });
        settle(self.cx);
        self.cx.read(|cx| {
            let shell = self.shell.read(cx);
            let tab = shell.active_tab_id().expect("aba");
            let view = base_blocks(shell).read(cx).view(tab, DOC);
            (tab, view.expect("tabela do bloco"))
        })
    }

    fn block_count(&mut self) -> usize {
        self.cx
            .read(|cx| base_blocks(self.shell.read(cx)).read(cx).len())
    }
}

#[gpui_kit::test]
fn the_block_shows_the_rows_of_the_file_and_leaves_the_note_alone(cx: &mut TestAppContext) {
    let note = note_with_block();
    let mut notes = with_base(DOC);
    notes.push(("n.md", &note));
    let mut h = open(cx, &notes);
    let file = h.base("x.base");
    let rows = h.cx.read(|cx| file.read(cx).rows(cx));
    let (_, block) = h.block("n.md");
    h.cx.read(|cx| {
        assert_eq!(block.read(cx).rows(cx), rows);
        assert!(block.read(cx).note().is_none());
    });
    assert_eq!(h.read("n.md"), note);
}

#[gpui_kit::test]
fn editing_through_the_block_writes_the_note_of_the_row(cx: &mut TestAppContext) {
    let note = note_with_block();
    let mut notes = with_base(DOC);
    notes.push(("n.md", &note));
    let mut h = open(cx, &notes);
    let (_, block) = h.block("n.md");
    h.edit_cell(&block, 1, 1, "feito");
    h.keys("enter");
    assert_eq!(
        h.read("Projetos/beta.md"),
        "---\nstatus: feito\nhoras: 3\n---\n"
    );
    assert_eq!(h.read("Projetos/alfa.md"), NOTES[0].1);
    assert_eq!(h.read("n.md"), note);
}

#[gpui_kit::test]
fn tables_of_removed_blocks_are_dropped(cx: &mut TestAppContext) {
    let note = note_with_block();
    let mut notes = with_base(DOC);
    notes.push(("n.md", &note));
    let mut h = open(cx, &notes);
    h.block("n.md");
    assert_eq!(h.block_count(), 1);
    h.keys("ctrl-a");
    h.type_text("sem bloco");
    assert_eq!(h.block_count(), 0);
}

#[gpui_kit::test]
fn closing_the_tab_drops_its_tables(cx: &mut TestAppContext) {
    let note = note_with_block();
    let mut notes = with_base(DOC);
    notes.push(("n.md", &note));
    let mut h = open(cx, &notes);
    h.block("n.md");
    assert_eq!(h.block_count(), 1);
    h.close_tab();
    assert_eq!(h.block_count(), 0);
}

#[gpui_kit::test]
fn clicking_the_block_keeps_the_table_instead_of_revealing_the_yaml(cx: &mut TestAppContext) {
    let note = note_with_block();
    let mut notes = with_base(DOC);
    notes.push(("n.md", &note));
    let mut h = open(cx, &notes);
    h.block("n.md");
    let at = h.cx.debug_bounds("base-block").expect("tabela").center();
    h.cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::default());
    h.cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::default());
    assert!(h.cx.debug_bounds("base-block").is_some());
}

impl Harness<'_> {
    /// A tabela do embed `body` na aba aberta.
    fn embed(&mut self, body: &str) -> Option<Entity<BaseView>> {
        self.cx.read(|cx| {
            let shell = self.shell.read(cx);
            let tab = shell.active_tab_id()?;
            base_blocks(shell).read(cx).view(tab, body)
        })
    }
}

fn open_embed<'a>(cx: &'a mut TestAppContext, base: &str) -> Harness<'a> {
    let mut notes = with_base(base);
    notes.push(("n.md", "Antes.\n\n![[x.base]]\n"));
    let h = open(cx, &notes);
    let file = h.vault.path().join("n.md");
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&file, window, cx));
    });
    settle(h.cx);
    h
}

#[gpui_kit::test]
fn embedding_a_base_shows_its_rows_without_interaction(cx: &mut TestAppContext) {
    let mut h = open_embed(cx, DOC);
    let view = h.embed(DOC).expect("tabela do embed");
    h.cx.read(|cx| {
        assert_eq!(
            view.read(cx).rows(cx),
            [
                ["alfa", "ativo", "2026-03-20", "8"],
                ["beta", "parado", "", "3"]
            ]
        );
    });
    h.edit_cell(&view, 1, 1, "feito");
    h.keys("enter");
    assert_eq!(h.read("Projetos/beta.md"), NOTES[1].1);
}

#[gpui_kit::test]
fn changing_the_base_updates_the_embed(cx: &mut TestAppContext) {
    let mut h = open_embed(cx, DOC);
    let changed = DOC.replace("Projetos", "Nada");
    std::fs::write(h.vault.path().join("x.base"), &changed).unwrap();
    h.sync("x.base");
    settle(h.cx);
    assert!(h.embed(DOC).is_none(), "a tabela antiga foi descartada");
    let view = h.embed(&changed).expect("tabela nova");
    h.cx.read(|cx| assert!(view.read(cx).rows(cx).is_empty()));
}

#[gpui_kit::test]
fn a_base_with_backticks_in_a_value_is_embedded_whole(cx: &mut TestAppContext) {
    let tricky = DOC.replace("views:", "# ```` e ``` aqui\nviews:");
    let mut h = open_embed(cx, &tricky);
    let view = h.embed(&tricky).expect("tabela do embed inteiro");
    h.cx.read(|cx| {
        assert!(view.read(cx).error().is_none());
        assert_eq!(view.read(cx).rows(cx).len(), 2);
    });
}

#[gpui_kit::test]
fn two_blocks_of_an_embedded_note_keep_their_tables(cx: &mut TestAppContext) {
    let (a, b) = (DOC.to_owned(), DOC.replace("Projetos", "Nada"));
    let fenced = |s: &str| format!("```base\n{s}```\n");
    let other = format!("{}\n{}", fenced(&a), fenced(&b));
    let mut notes = with_base(DOC);
    notes.push(("o.md", &other));
    notes.push(("n.md", "Antes.\n\n![[o]]\n"));
    let mut h = open(cx, &notes);
    let file = h.vault.path().join("n.md");
    let shell = h.shell.clone();
    h.cx.update(|window, cx| {
        shell.update(cx, |shell, cx| shell.open_external(&file, window, cx));
    });
    settle(h.cx);
    let first = (h.embed(&a), h.embed(&b));
    assert!(first.0.is_some() && first.1.is_some());
    assert_eq!(h.block_count(), 2);
    settle(h.cx);
    assert_eq!(h.embed(&a), first.0);
    assert_eq!(h.embed(&b), first.1);
    assert_eq!(h.block_count(), 2);
}

#[gpui_kit::test]
fn a_malformed_base_shows_the_error_in_the_embed(cx: &mut TestAppContext) {
    let bad = "views: [\n";
    let mut h = open_embed(cx, bad);
    let view = h.embed(bad).expect("tabela do embed");
    h.cx.read(|cx| assert!(view.read(cx).error().is_some()));
}

#[gpui_kit::test]
fn arrows_move_the_cell_and_enter_edits_and_confirms_with_the_keyboard(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    h.keys("down right");
    h.cx.read(|cx| assert_eq!(view.read(cx).selected_cell(cx), Some((1, 1))));
    h.keys("enter");
    h.cx.read(|cx| assert!(view.read(cx).is_editing()));
    h.keys("ctrl-a");
    h.type_text("feito");
    h.keys("enter");
    h.cx.read(|cx| assert!(!view.read(cx).is_editing()));
    assert_eq!(
        h.read("Projetos/beta.md"),
        "---\nstatus: feito\nhoras: 3\n---\n"
    );
}

#[gpui_kit::test]
fn escape_leaves_the_edit_and_tab_leaves_the_table(cx: &mut TestAppContext) {
    let mut h = open(cx, &with_base(DOC));
    let view = h.base("x.base");
    h.keys("down right enter");
    h.type_text("xx");
    h.keys("escape");
    h.cx.read(|cx| assert!(!view.read(cx).is_editing()));
    assert_eq!(h.read("Projetos/beta.md"), NOTES[1].1);
    h.cx.read(|cx| assert_eq!(view.read(cx).selected_cell(cx), Some((1, 1))));
    h.keys("tab down");
    h.cx.read(|cx| assert_eq!(view.read(cx).selected_cell(cx), Some((1, 1))));
}

#[gpui_kit::test]
fn a_checkbox_cell_toggles_without_opening_a_field(cx: &mut TestAppContext) {
    let doc =
        "views:\n  - type: table\n    name: T\n    order:\n      - file.name\n      - feito\n";
    let mut h = open(cx, &[("x.base", doc), ("a.md", "---\nfeito: false\n---\n")]);
    let view = h.base("x.base");
    for expected in ["true", "false"] {
        h.cx.update(|window, cx| {
            view.update(cx, |view, cx| view.begin_edit(0, 1, window, cx));
        });
        settle(h.cx);
        h.cx.read(|cx| assert!(!view.read(cx).is_editing()));
        assert!(h.read("a.md").contains(&format!("feito: {expected}")));
    }
}
