use std::sync::Arc;

use crate::diagram::check;
use crate::{Failure, Measure, Palette, draw};

fn palette(dark: bool) -> Palette {
    let (canvas, node, text) = if dark {
        ([11, 11, 12], [25, 25, 28], [0xec, 0xec, 0xef])
    } else {
        ([255, 255, 255], [246, 246, 244], [0x1a, 0x1a, 0x1c])
    };
    Palette {
        dark,
        font: "Segoe UI".into(),
        canvas,
        node,
        callout: [34, 34, 38],
        guide: [58, 58, 64],
        connector: [142, 142, 150],
        text,
        muted: [182, 182, 189],
        accent: [249, 115, 22],
        info: [91, 157, 255],
        success: [0, 188, 125],
        warning: [254, 154, 0],
        danger: [255, 92, 99],
    }
}

fn measure() -> Measure {
    Arc::new(|text, font| Some(text.chars().count() as f64 * f64::from(font.size) * 0.6))
}

fn dark(body: &str) -> Result<String, Failure> {
    draw(body, &palette(true), &measure())
}

fn drawn(body: &str) -> String {
    dark(body).unwrap_or_else(|failure| panic!("{body}: {failure:?}"))
}

const SAMPLES: [(&str, &str); 6] = [
    ("flowchart LR\n  A([Rascunho]) --> B[Revisão]\n", "Revisão"),
    (
        "sequenceDiagram\n  participant A as Autor\n  participant R as Revisão\n  A->>R: até sexta\n",
        "até sexta",
    ),
    (
        "classDiagram\n  class Nota {\n    +String título\n    +salvar()\n  }\n",
        "título",
    ),
    (
        "stateDiagram-v2\n  [*] --> Aberta\n  Aberta --> Concluída : começar\n",
        "Concluída",
    ),
    ("erDiagram\n  VAULT ||--o{ NOTA : contém\n", "contém"),
    (
        "gantt\n  title Lançamento\n  dateFormat YYYY-MM-DD\n  section Texto\n  Revisão :a, 2026-12-14, 5d\n",
        "Lançamento",
    ),
];

#[test]
fn the_samples_draw_with_accents_and_the_theme_text_colour() {
    for (body, word) in SAMPLES {
        let svg = drawn(body);
        assert!(svg.contains("<svg"), "{body}");
        assert!(svg.contains(word), "{word}: {svg}");
        assert!(svg.to_ascii_lowercase().contains("#ececef"), "{body}");
    }
}

#[test]
fn light_and_dark_differ() {
    let (body, _) = SAMPLES[0];
    let light = draw(body, &palette(false), &measure()).unwrap();
    assert!(light.to_ascii_lowercase().contains("#1a1a1c"));
    assert_ne!(light, drawn(body));
}

#[test]
fn each_failure() {
    assert_eq!(dark("  \n\t\n"), Err(Failure::Empty));
    assert_eq!(
        dark("%% nota\nfluxo LR\n  A --> B\n"),
        Err(Failure::Unknown {
            word: "fluxo".into()
        })
    );
    assert_eq!(dark("%% só um comentário\n"), Err(Failure::Empty));
    let big = format!("flowchart LR\n%% {}\n", "x".repeat(101 * 1024));
    assert_eq!(dark(&big), Err(Failure::TooLarge));
    let hand = "---\nconfig:\n  look: handDrawn\n---\nflowchart LR\n  A --> B\n";
    assert_eq!(dark(hand), Err(Failure::Unsupported));
}

#[test]
fn a_syntax_error_names_the_line_also_with_crlf() {
    let body = "flowchart LR\n  A --> B\n  B --> C{Aprovado?\n  C --> D\n";
    for body in [body.to_owned(), body.replace('\n', "\r\n")] {
        let Err(Failure::Syntax { line, excerpt, .. }) = dark(&body) else {
            panic!("{:?}", dark(&body));
        };
        assert_eq!((line, excerpt.as_str()), (3, "C{Aprovado?"));
    }
}

/// Os endereços que sobram, fora os nomes de espaço do XML.
fn addresses(svg: &str) -> String {
    svg.replace("http://www.w3.org/", "")
}

#[test]
fn nothing_executable_nor_external_stays() {
    let svg = drawn(
        "flowchart LR\n  A[\"<script>alert(1)</script>\"] --> B\n  click A \"javascript:alert(1)\"\n  click B href \"https://exemplo.com\" \"dica\"\n  style A fill:url(https://exemplo.com/x)\n",
    );
    let svg = addresses(&svg);
    for needle in ["<script", "javascript:", "exemplo.com", "http"] {
        assert!(!svg.contains(needle), "{needle}: {svg}");
    }
}

#[test]
fn the_check_keeps_only_local_addresses() {
    let svg = concat!(
        r##"<style>@import url("https://a.com/x.css");.n{fill:url(#grad)}</style>"##,
        r##"<a xlink:href="https://a.com/" target="_blank"><use href='#no'/></a>"##,
        r##"<rect style="fill:URL( https://a.com/y )" marker-end="url(#seta)"/>"##,
        r##"<text>url(https://a.com) href="x"</text>"##,
    );
    assert_eq!(
        check(svg),
        concat!(
            r##"<style> none;.n{fill:url(#grad)}</style>"##,
            r##"<a target="_blank"><use href='#no'/></a>"##,
            r##"<rect style="fill:none" marker-end="url(#seta)"/>"##,
            r##"<text>url(https://a.com) href="x"</text>"##,
        )
    );
}

#[test]
fn html_marks_leave_the_label() {
    let svg = drawn("flowchart LR\n  A[\"<b>forte</b> e <i>leve</i>\"] --> B\n");
    assert!(svg.contains("forte") && !svg.contains("&lt;b"), "{svg}");
}

#[test]
fn a_header_title_and_markdown_draw() {
    let svg = drawn("---\ntitle: Meu fluxo\n---\nflowchart LR\n  A --> B\n");
    assert!(svg.contains("Meu fluxo"), "{svg}");
    let svg = drawn("flowchart LR\n  A[\"`**forte**`\"] --> B\n");
    assert!(svg.contains("forte") && !svg.contains("**"), "{svg}");
}

#[test]
fn a_node_named_link_is_not_a_link() {
    assert!(drawn("flowchart LR\n  link --> Destino\n").contains("Destino"));
}

#[test]
fn a_link_that_survives_the_cleaning_loses_the_address() {
    let svg = drawn("flowchart LR\n  A --> B; click B href \"https://exemplo.com\"\n");
    assert!(svg.contains("<a ") && !svg.contains("exemplo.com"), "{svg}");
}
