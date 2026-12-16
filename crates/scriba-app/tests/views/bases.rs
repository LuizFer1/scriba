//! Arquivos `.base` abertos como tabela, sobre um vault temporário.

use super::*;
use scriba_app::views::base::BaseView;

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
            .read(|cx| shell.read(cx).active_base())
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
        assert_eq!(view.error(), Some("não suportado: formula"));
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
            shell.update(cx, |shell, cx| shell.toggle_base_source(window, cx));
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
    let file = h.vault.path().join("Projetos/beta.md");
    std::fs::write(file, "---\nstatus: feito\nhoras: 3\n---\n").unwrap();
    let shell = h.shell.clone();
    h.cx.update(|_, cx| {
        let index = shell.read(cx).index().clone();
        let path = scriba_core::vault::VaultPath::new("Projetos/beta.md").unwrap();
        let scope = scriba_app::workspace::index::Scope::Paths([path].into());
        index.update(cx, |index, cx| index.sync(scope, cx));
    });
    settle(h.cx);
    h.cx.read(|cx| assert_eq!(view.read(cx).rows(cx)[1][1], "feito"));
}
