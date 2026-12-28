use std::sync::Arc;
use std::time::Duration;

use crate::diagram::{check, render};
use crate::error::first_word;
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

/// O fundo é o de quem mostra: a nota, um callout ou a página exportada.
#[test]
fn the_background_is_transparent() {
    for (body, _) in SAMPLES {
        let svg = drawn(body).to_ascii_lowercase();
        let canvas = svg.split('<').find(|tag| tag.contains("\"canvas\""));
        assert!(
            canvas.is_none_or(|tag| !tag.contains("#0b0b0c")),
            "{canvas:?}"
        );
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

/// `htmlLabels: true` poria os rótulos em `<foreignObject>`, que não é
/// desenhado e deixa passar o HTML deles.
#[test]
fn html_labels_stay_off() {
    let chart = "flowchart LR\n  A[\"<img src='https://exemplo.com/x.png'>Rótulo\"] -->|leva| B\n";
    let root = "htmlLabels";
    for body in [
        format!("%%{{init: {{\"{root}\": true}}}}%%\n{chart}"),
        format!("%%{{init: {{\"flowchart\": {{\"{root}\": true}}}}}}%%\n{chart}"),
        format!("---\nconfig:\n  {root}: true\n---\n{chart}"),
        format!("---\nconfig:\n  flowchart:\n    {root}: true\n---\n{chart}"),
    ] {
        let svg = drawn(&body);
        assert!(!svg.contains("<foreignObject"), "{body}: {svg}");
        assert!(svg.contains("<text") && svg.contains("leva"), "{svg}");
        assert!(!svg.contains("<img") && !svg.contains(" src="), "{svg}");
    }
}

/// Os tipos que o Mermaid costuma rotular em HTML também desenham.
#[test]
fn other_kinds_draw_without_html() {
    for body in [
        "mindmap\n  root((Notas))\n    Ideias\n",
        "kanban\n  Fazer\n    t1[Escrever]\n",
        "block-beta\n  columns 2\n  a[\"Um\"] b\n",
        "journey\n  title Dia\n  section Manhã\n    Ler: 5: Eu\n",
        "architecture-beta\n  service db(database)[Banco]\n",
        "C4Context\n  Person(a, \"Autor\")\n",
        "requirementDiagram\n  requirement r {\n    id: 1\n    text: algo\n  }\n",
        "timeline\n  2026 : lançamento\n",
        "quadrantChart\n  Nota: [0.3, 0.6]\n",
        "gitGraph\n  commit\n",
    ] {
        let svg = drawn(body);
        assert!(!svg.contains("<foreignObject"), "{body}: {svg}");
    }
}

#[test]
fn the_check_reads_past_a_quoted_bracket_and_drops_sources() {
    assert_eq!(
        check(r#"<image href="https://a.com/a>b.png" width="1"/>"#),
        r#"<image width="1"/>"#
    );
    assert_eq!(
        check(r#"<a title="a>b" href="https://a.com"><img src="x" srcset='y 2x' alt="z"/></a>"#),
        r#"<a title="a>b"><img alt="z"/></a>"#
    );
}

#[test]
fn statements_that_only_look_like_links_stay() {
    for body in [
        "erDiagram\n  link ||--o{ nota : tem\n",
        "flowchart LR\n  link o--o nota\n",
        "flowchart LR\n  link --> B[\"nota\"]\n",
        "mindmap\n  root\n    click nota\n",
        "timeline\n  click nota : 2026\n",
        "erDiagram\n  click {\n    string nota\n  }\n",
        "stateDiagram-v2\n  A --> B\n  note right of A\n    click aqui para a nota\n  end note\n",
        "flowchart LR\n  A[\"texto\n  click aqui nota\n  fim\"] --> B\n",
    ] {
        assert!(drawn(body).contains("nota"), "{body}");
    }
}

/// Com um link, o `merman` trocaria de desenho e deixaria as cores do tema.
#[test]
fn a_link_statement_changes_nothing_in_the_drawing() {
    for (body, links) in [
        (
            "flowchart LR\n  A --> B\n",
            "  click A \"https://e.com\" \"dica\" _blank\n  click B href \"https://e.com\"\n  click A funcao \"dica\"\n  click B call funcao(\"x\")\n  click A funcao\n",
        ),
        (
            "stateDiagram-v2\n  A --> B\n",
            "  click A href \"https://e.com\" \"dica\"\n",
        ),
        (
            "gantt\n  dateFormat YYYY-MM-DD\n  section S\n  T :a1, 2026-12-14, 5d\n",
            "  click a1 href \"https://e.com\"\n",
        ),
        (
            "sequenceDiagram\n  participant A\n  A->>A: oi\n",
            "  link A: Painel @ https://e.com\n  links A: {\"Wiki\": \"https://e.com\"}\n",
        ),
    ] {
        // O `id` sai do corpo, que tem as linhas dos links em branco.
        let blank = "\n".repeat(links.lines().count());
        assert_eq!(
            drawn(&format!("{body}{links}")),
            drawn(&format!("{body}{blank}")),
            "{body}"
        );
    }
}

#[test]
fn a_missed_deadline_is_not_a_size_limit() {
    let body = SAMPLES[0].0;
    let late = render(body, &palette(true), &measure(), Duration::ZERO);
    assert_eq!(late, Err(Failure::TooSlow));
}

#[test]
fn the_kind_comes_after_a_directive_of_many_lines() {
    for body in [
        "%%{init: {\n  \"theme\": \"dark\"\n}}%%\n%% nota\nfluxo LR\n",
        "%%{init: {}}%%\nfluxo LR\n",
        "---\ntitle: x\n---\nfluxo LR\n",
    ] {
        assert_eq!(first_word(body), Some("fluxo"), "{body}");
    }
}
