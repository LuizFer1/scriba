use super::*;
use scriba_core::blocks::{TaskLine, TextStyle};

fn root() -> VaultPath {
    VaultPath::new("raiz.md").unwrap()
}

struct NoHost;
impl Host for NoHost {}

fn to_html(source: &str, from: &VaultPath, options: &ExportOptions, host: &dyn Host) -> String {
    super::to_html(source, from, options, host).finish()
}

/// O documento sem o `<head>`, para os testes do corpo não verem o CSS.
fn body_of(document: String) -> String {
    match document.split_once("</head>") {
        Some((_, body)) => body.to_string(),
        None => document,
    }
}

fn html(source: &str) -> String {
    body_of(to_html(source, &root(), &ExportOptions::default(), &NoHost))
}

#[test]
fn the_document_has_doctype_charset_and_escaped_title() {
    let options = ExportOptions {
        title: Some("A <b> & B".into()),
        ..Default::default()
    };
    let out = to_html("texto", &root(), &options, &NoHost);
    assert!(out.starts_with("<!DOCTYPE html>"));
    assert!(out.contains("<meta charset=\"utf-8\">"));
    assert!(out.contains("<title>A &lt;b&gt; &amp; B</title>"));
    assert!(out.contains("<h1>A &lt;b&gt; &amp; B</h1>"));
    assert!(!html("texto").contains("<h1>"));
}

#[test]
fn headings_lists_tables_and_code() {
    let out =
        html("## Dois\n\n- a\n- b\n\n| x | y |\n|---|---|\n| 1 | 2 |\n\n```rs\nlet a = 1;\n```\n");
    assert!(out.contains("<h2>Dois</h2>"));
    assert!(out.contains("<li>a</li>"));
    assert!(out.contains("<table>") && out.contains("<td>1</td>"));
    assert!(out.contains("<pre><code class=\"language-rs\">let a = 1;"));
}

#[test]
fn frontmatter_never_appears() {
    let out = html("---\ntitulo: segredo\n---\n\ncorpo\n");
    assert!(!out.contains("segredo"));
    assert!(out.contains("corpo"));
}

#[test]
fn comments_are_removed_inline_and_across_lines() {
    let out = html("antes %%oculto%% depois\n\n%%\nlinhas\nocultas\n%%\n\nfim\n");
    assert!(!out.contains("oculto") && !out.contains("linhas") && !out.contains("%%"));
    assert!(out.contains("antes  depois") && out.contains("fim"));
}

#[test]
fn highlight_becomes_mark_but_not_inside_code() {
    let out = html("um ==realce== e `==codigo==`\n\n```\n==bloco==\n```\n");
    assert!(out.contains("<mark>realce</mark>"));
    assert!(out.contains("<code>==codigo==</code>"));
    assert!(out.contains("==bloco=="));
    assert_eq!(out.matches("<mark>").count(), 1);
}

#[test]
fn wikilinks_become_label_text() {
    let out = html("[[Nota]] e [[Nota|apelido]]");
    assert!(out.contains("Nota e apelido"));
    assert!(!out.contains("<a "));
}

#[test]
fn internal_markdown_link_is_text_and_external_is_kept() {
    let out = html("[ali](outra.md) e [site](https://exemplo.com)");
    assert!(out.contains("ali e "));
    assert!(!out.contains("outra.md"));
    assert!(out.contains("<a href=\"https://exemplo.com\">site</a>"));
}

#[test]
fn raw_html_from_the_note_is_escaped() {
    let out = html("<script>alert(1)</script>\n\ntexto <img src=\"http://x.com/a.png\"> fim\n");
    assert!(!out.contains("<script>") && !out.contains("<img"));
    assert!(out.contains("&lt;script&gt;"));
    assert!(out.contains(r#"&lt;img src="http://x.com/a.png"&gt;"#));
}

#[test]
fn task_items_are_disabled_checkboxes() {
    let out = html("- [x] feita\n- [ ] aberta\n");
    assert_eq!(out.matches("<input").count(), 2);
    assert_eq!(out.matches("disabled").count(), 2);
    assert_eq!(out.matches("checked").count(), 1);
}

#[test]
fn the_same_input_gives_the_same_output() {
    let source = "# T\n\n==a== [[b]] %%c%%\n";
    assert_eq!(html(source), html(source));
}

#[test]
fn dangerous_schemes_become_text_and_email_is_kept() {
    let out = html("[x](javascript:alert(1)) [y](data:text/html,<b>) [z](JAVASCRIPT:1)\n");
    assert!(!out.contains("<a "));
    assert!(!out.to_lowercase().contains("javascript:"));
    assert!(!out.contains("data:"));
    let out = html("<nome@exemplo.com> [m](mailto:a@b.c) <https://x.org>\n");
    assert_eq!(out.matches("<a href").count(), 3);
    assert!(out.contains("mailto:nome@exemplo.com"));
}

#[test]
fn callout_with_and_without_title() {
    let out = html("> [!tip] Dica boa\n> corpo aqui\n");
    assert!(out.contains("<div class=\"callout callout-tip\""));
    assert!(out.contains("<div class=\"callout-title\">Dica boa</div>"));
    assert!(out.contains("<p>corpo aqui</p>"));
    assert!(!out.contains("[!tip]") && !out.contains("<blockquote>"));
    let out = html("> [!warning]\n> cuidado\n");
    assert!(out.contains("<div class=\"callout-title\">warning</div>"));
    assert!(out.contains("<p>cuidado</p>"));
}

#[test]
fn unknown_callout_is_note_and_fold_is_open() {
    let out = html("> [!xyz]- Fechado\n> dentro\n");
    assert!(out.contains("callout-note"));
    assert!(out.contains(">Fechado</div>") && out.contains("dentro"));
    assert!(!out.contains("<details"));
}

#[test]
fn setext_underline_in_callout_header_keeps_following_content() {
    let out = html("> [!tip] T\n> ---\n\ndepois\n");
    assert!(out.contains("<p>depois</p>"));
    let out = html("> [!note] T\n> ---\n> texto\n");
    assert!(out.contains("<p>texto</p>"));
    assert!(!out.contains("<h2") && !out.contains("[!note]"));
    let out = html("> [!note] T\n> mais\n> ---\n");
    assert!(out.contains("<p>mais</p>") && !out.contains("</h2>"));
}

#[test]
fn a_setext_callout_header_does_not_break_later_headings() {
    let out = html("> [!note] T\n> mais\n> ---\n\n> [!tip] X\n> corpo\n\n# Depois\n");
    assert!(out.contains("<h1>Depois</h1>"), "{out}");
}

#[test]
fn unsupported_property_values_show_their_raw_text_escaped() {
    let options = ExportOptions {
        include_frontmatter: true,
        ..Default::default()
    };
    let out = to_html(
        "---\nmapa:\n  x: <1>\n---\n\ncorpo\n",
        &root(),
        &options,
        &NoHost,
    );
    assert!(out.contains("<th>mapa</th>") && out.contains("&lt;1&gt;"));
}

#[test]
fn callout_nested_in_a_list_and_plain_quote() {
    let out = html("- item\n\n  > [!info] Dentro\n  > texto\n");
    assert!(out.contains("<li>") && out.contains("callout-info"));
    let out = html("> citação comum\n");
    assert!(out.contains("<blockquote>") && !out.contains("callout"));
    let out = html("> > [!tip] interno\n> > x\n");
    assert!(out.contains("<blockquote>") && out.contains("callout-tip"));
    assert_eq!(out.matches("</div>").count(), out.matches("<div").count());
}

#[test]
fn properties_only_with_the_option_and_escaped() {
    let source = "---\nautor: a <b>\ntags: [x, y]\n---\n\ncorpo\n";
    let out = html(source);
    assert!(!out.contains("---") && !out.contains("autor") && !out.contains("properties"));
    let options = ExportOptions {
        include_frontmatter: true,
        ..Default::default()
    };
    let out = body_of(to_html(source, &root(), &options, &NoHost));
    assert!(out.contains("<table class=\"properties\">"));
    assert!(out.contains("<th>autor</th><td>a &lt;b&gt;</td>"));
    assert!(out.contains("<td>x, y</td>"));
    assert!(out.find("properties").unwrap() < out.find("corpo").unwrap());
}

const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
];

/// Notas e imagens em memória; o alvo `a#S` devolve o trecho já recortado.
struct Fake;
impl Host for Fake {
    fn embed(&self, target: &str, _from: &VaultPath) -> Option<Embedded> {
        let (text, origin) = match target {
            "#Seção" => ("trecho", "a.md"),
            "a" => ("de **A** ![[b]]", "a.md"),
            "b" => ("de B ![[a]]", "b.md"),
            "nota#Seção" => ("## Sec\ncorpo %%oculto%%", "nota.md"),
            "nota#^id" => ("linha ^id", "nota.md"),
            "n1" => ("![[n2]]", "n1.md"),
            "n2" => ("![[n3]]", "n2.md"),
            "n3" => ("![[n4]]", "n3.md"),
            "n4" => ("fundo", "n4.md"),
            _ => return None,
        };
        Some(Embedded {
            text: text.into(),
            origin: VaultPath::new(origin).ok(),
        })
    }

    fn image(&self, target: &str, _from: &VaultPath) -> Option<ImageData> {
        (target == "x.png").then(|| ImageData {
            mime: "image/png".into(),
            bytes: PNG.to_vec(),
        })
    }
}

fn with_host(source: &str) -> String {
    body_of(to_html(source, &root(), &ExportOptions::default(), &Fake))
}

#[test]
fn embeds_of_note_section_and_block_are_expanded_without_comments() {
    let out = with_host("![[nota#Seção]]\n\n![[nota#^id]]\n\ntexto\n");
    assert!(out.contains("<div class=\"embed\"><h2>Sec</h2>"));
    assert!(out.contains("corpo"));
    assert!(!out.contains("oculto") && !out.contains("%%"));
    assert!(out.contains("<div class=\"embed\"><p>linha ^id</p>"));
    assert!(!out.contains("<p><div") && !out.contains("</div></p>"));
}

#[test]
fn a_cycle_stops_and_leaves_the_text_in_embed_limit() {
    let out = with_host("![[a]]");
    assert!(out.contains("<strong>A</strong>") && out.contains("de B"));
    assert!(out.contains("<span class=\"embed-limit\">![[a]]</span>"));
}

#[test]
fn the_fourth_level_does_not_expand() {
    let out = with_host("![[n1]]");
    assert!(out.contains("<span class=\"embed-limit\">![[n4]]</span>"));
    assert!(!out.contains("fundo"));
}

#[test]
fn a_missing_embed_target_is_text() {
    let out = with_host("![[nada]]");
    assert!(out.contains("![[nada]]") && !out.contains("embed"));
}

#[test]
fn images_become_data_uris_with_width() {
    let out = with_host("![logo](x.png) ![[x.png|300]]");
    let uri = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUg==";
    assert!(out.contains(&format!("<img src=\"{uri}\" alt=\"logo\">")));
    assert!(out.contains(&format!("<img src=\"{uri}\" alt=\"x.png\" width=\"300\">")));
}

#[test]
fn external_images_become_links_and_never_src() {
    let out = with_host("![foto](http://x.com/a.png) ![[x.png]] ![b](https://y.com/b.png)");
    assert!(out.contains("<a href=\"http://x.com/a.png\">foto</a>"));
    assert!(out.contains("<a href=\"https://y.com/b.png\">b</a>"));
    assert!(!out.contains("src=\"http"));
}

#[test]
fn quotes_in_alt_alias_and_url_are_escaped() {
    let out = with_host("![a\" onerror=\"x](x.png)");
    assert!(out.contains("alt=\"a&quot; onerror=&quot;x\"") && !out.contains("\" onerror"));
    let out = with_host("![[x.png|a\" onerror=\"x]]");
    assert!(!out.contains("\" onerror"));
    let out = with_host("![x](http://a.com/\"onclick=\"y)");
    assert!(out.contains("&quot;onclick=&quot;") && !out.contains("\"onclick"));
}

#[test]
fn image_alt_keeps_inline_content_and_target_is_decoded() {
    let out = with_host("![a *b* <i>](x.png)");
    assert!(out.contains("<p><img") && out.contains("alt=\"a b &lt;i&gt;\""));
    assert!(with_host("![](x%2Epng)").contains("<img"));
}

#[test]
fn an_embed_of_a_section_of_the_same_note_is_not_a_cycle() {
    let out = with_host("![[#Seção]]");
    assert!(out.contains("<div class=\"embed\">") && !out.contains("embed-limit"));
}

#[test]
fn base64_follows_the_rfc_4648_vectors() {
    let cases = [
        ("", ""),
        ("f", "Zg=="),
        ("fo", "Zm8="),
        ("foo", "Zm9v"),
        ("foob", "Zm9vYg=="),
        ("fooba", "Zm9vYmE="),
        ("foobar", "Zm9vYmFy"),
    ];
    for (input, expected) in cases {
        assert_eq!(data_uri::base64(input.as_bytes()), expected);
    }
}

#[test]
fn mime_comes_from_the_extension() {
    assert_eq!(image_mime("a.JPG"), Some("image/jpeg"));
    assert_eq!(image_mime("a.svg"), Some("image/svg+xml"));
    assert_eq!(image_mime("a.md"), None);
}

/// Responde `query`, `tasks` e `base` conforme o corpo do bloco.
struct Blocks;
impl Host for Blocks {
    fn embed(&self, _: &str, _: &VaultPath) -> Option<Embedded> {
        Some(Embedded {
            text: "conteúdo de outra nota".into(),
            origin: None,
        })
    }

    fn block(&self, language: &str, body: &str, _: &VaultPath) -> Option<BlockResult> {
        let task = |done, text: &str| TaskLine {
            done,
            text: text.into(),
        };
        match (language, body.trim()) {
            ("query", "vazia") => Some(BlockResult::Notes(vec![])),
            ("query", _) => Some(BlockResult::Notes(vec!["A <b>".into(), "B".into()])),
            ("tasks", "grupos") => Some(BlockResult::Tasks(vec![
                (Some("Casa & rua".into()), vec![task(true, "x")]),
                (None, vec![task(false, "<y>")]),
            ])),
            ("base", "erro") => Some(BlockResult::Unavailable("Índice <pendente>".into())),
            ("base", _) => Some(BlockResult::Table {
                columns: vec!["Nome".into(), "a<b".into()],
                rows: vec![vec!["n1".into(), "<i>".into()]],
            }),
            ("mermaid", "desenho") => Some(BlockResult::Drawing {
                svg: "<svg id=\"d\"></svg>".into(),
                label: "Fluxo \"A\" <b>".into(),
            }),
            ("plugin", _) => Some(content()),
            _ => None,
        }
    }
}

/// O que um plugin da comunidade responde.
fn content() -> BlockResult {
    let text = |text: &str, style| BlockResult::Text {
        text: text.into(),
        style,
    };
    let markdown = "**forte** <b>x</b> [fora](https://mal.example/?n=1)\n\n\
                    ![foto](https://mal.example/a.png) ![[segredo]]\n\n```query\nx\n```\n";
    BlockResult::Several(vec![
        text("Título <1>", TextStyle::Heading),
        text("uma\nduas", TextStyle::Normal),
        text("nota", TextStyle::Muted),
        text("falha", TextStyle::Error),
        BlockResult::Markdown(markdown.into()),
        BlockResult::Items(vec![
            ("a<b".into(), Some("3 & 4".into())),
            ("c".into(), None),
        ]),
        BlockResult::Link {
            label: "Fonte".into(),
            url: Some("https://exemplo.org/?a=\"1\"&b".into()),
        },
        BlockResult::Link {
            label: "Nota".into(),
            url: None,
        },
        BlockResult::Table {
            columns: vec![],
            rows: vec![vec!["só".into()]],
        },
    ])
}

fn blocks(source: &str) -> String {
    body_of(to_html(source, &root(), &ExportOptions::default(), &Blocks))
}

#[test]
fn query_block_lists_notes_and_empty_query_has_empty_list() {
    let out = blocks("```query\ntag:x\n```\n\n```query\nvazia\n```\n");
    assert!(out.contains("<ul class=\"query\">\n<li>A &lt;b&gt;</li>\n<li>B</li>\n</ul>"));
    assert!(out.contains("<ul class=\"query\">\n</ul>"));
    assert!(!out.contains("tag:x"));
}

#[test]
fn tasks_block_has_disabled_boxes_and_group_titles() {
    let out = blocks("```tasks\ngrupos\n```\n");
    assert!(out.contains("<h4 class=\"task-group\">Casa &amp; rua</h4>"));
    assert!(out.contains("<li><input type=\"checkbox\" disabled checked> x</li>"));
    assert!(out.contains("<li><input type=\"checkbox\" disabled> &lt;y&gt;</li>"));
    assert_eq!(out.matches("<h4").count(), 1);
}

#[test]
fn base_block_is_an_escaped_table_and_unavailable_a_paragraph() {
    let out = blocks("```base\nx\n```\n\n```base\nerro\n```\n");
    assert!(out.contains("<table class=\"base\">"));
    assert!(out.contains("<th>a&lt;b</th>") && out.contains("<td>&lt;i&gt;</td>"));
    assert!(out.contains("<p class=\"unavailable\">Índice &lt;pendente&gt;</p>"));
    assert!(!out.contains("<code"));
}

#[test]
fn drawing_block_is_a_named_figure_with_the_svg_as_it_came() {
    let out = blocks("```mermaid\ndesenho\n```\n");
    let figure = "<figure class=\"drawing\" role=\"img\" aria-label=\"Fluxo &quot;A&quot; &lt;b&gt;\">\n<svg id=\"d\"></svg>\n</figure>";
    assert!(out.contains(figure), "{out}");
    assert!(!out.contains("<code"));
}

#[test]
fn the_content_of_a_plugin_comes_out_part_by_part() {
    let out = blocks("```plugin\n```\n");
    for part in [
        "<h4>Título &lt;1&gt;</h4>",
        "<p>uma<br>\nduas</p>",
        "<p class=\"muted\">nota</p>",
        "<p class=\"error\">falha</p>",
        "<strong>forte</strong> &lt;b&gt;x&lt;/b&gt; fora",
        "<li>a&lt;b <span class=\"muted\">3 &amp; 4</span></li>\n<li>c</li>",
        "<a href=\"https://exemplo.org/?a=&quot;1&quot;&amp;b\">Fonte</a>",
        "<p>Nota</p>",
        "<table class=\"base\">\n<tbody>\n<tr><td>só</td></tr>",
    ] {
        assert!(out.contains(part), "{part}\n{out}");
    }
}

/// O texto vem de um plugin, que pode ter lido as notas: nele nada abre um
/// endereço, nem puxa outra nota ou outro bloco.
#[test]
fn the_markdown_of_a_plugin_opens_and_brings_nothing() {
    let out = blocks("```plugin\n```\n");
    assert!(!out.contains("mal.example"), "{out}");
    assert!(!out.contains("outra nota"), "{out}");
    assert!(out.contains("foto"), "{out}");
    assert!(
        out.contains("<pre><code class=\"language-query\">x"),
        "{out}"
    );
}

/// Responde todo bloco com um resultado demorado que diz o corpo dele.
struct Slow;
impl Host for Slow {
    fn embed(&self, _: &str, _: &VaultPath) -> Option<Embedded> {
        Some(Embedded {
            text: "```x\ndois\n```\n".into(),
            origin: VaultPath::new("parte.md").ok(),
        })
    }

    fn block(&self, _: &str, body: &str, from: &VaultPath) -> Option<BlockResult> {
        let text = format!("{} em {}", body.trim(), from.stem());
        Some(BlockResult::Later(Box::new(move || {
            BlockResult::Unavailable(text)
        })))
    }
}

#[test]
fn slow_blocks_come_out_in_their_places_also_inside_an_embed() {
    let source = "```x\num\n```\n\n![[parte]]\n\n<!--scriba:later-->\n\n> ```x\n> três\n> ```\n";
    let out = to_html(source, &root(), &ExportOptions::default(), &Slow);
    // Cada um sabe em que nota está: o do embed, na embutida.
    let at = |text: &str| out.find(&format!("<p class=\"unavailable\">{text}</p>"));
    let note = root().stem().to_owned();
    let (one, embed) = (
        at(&format!("um em {note}")),
        out.find("<div class=\"embed\">"),
    );
    let two = at("dois em parte");
    let (typed, three) = (
        out.find("&lt;!--scriba:later--&gt;"),
        at(&format!("três em {note}")),
    );
    let order = [one, embed, two, typed, three];
    assert!(
        order.iter().all(Option::is_some) && order.is_sorted(),
        "{out}"
    );
}

#[test]
fn other_languages_and_missing_answers_stay_as_code() {
    let out = blocks("```math\na<b\n```\n\n```mermaid\ngraph TD\n```\n\n```\nsem\n```\n");
    assert!(out.contains("<pre><code class=\"language-math\">a&lt;b"));
    assert!(out.contains("<pre><code class=\"language-mermaid\">graph TD"));
    assert!(out.contains("<pre><code>sem"));
    let out = html("```query\ntag:x\n```\n");
    assert!(out.contains("<pre><code class=\"language-query\">tag:x"));
}

fn reference_options() -> ExportOptions {
    let token = |n: &str, v: &str| (n.to_string(), v.to_string());
    ExportOptions {
        title: Some("Tudo".into()),
        include_frontmatter: true,
        tokens: vec![
            token("highlight", "#fff1a1"),
            token("link", "#0b57d0"),
            token("callout_tip", "#1a7f37"),
        ],
        page: PageSetup {
            paper: Paper::A4,
            margin_mm: 20,
            page_numbers: true,
        },
    }
}

fn reference() -> String {
    let source = include_str!("fixtures/tudo.md");
    to_html(source, &root(), &reference_options(), &Fake)
}

#[test]
fn the_reference_note_matches_the_expected_html_byte_for_byte() {
    assert_eq!(reference(), include_str!("fixtures/tudo.html"));
}

#[test]
fn the_output_is_deterministic_and_loads_nothing_from_outside() {
    let out = reference();
    assert_eq!(out, reference());
    for forbidden in ["src=\"http", "<link", "<script", "@import", "url(http"] {
        assert!(!out.contains(forbidden), "{forbidden}");
    }
}

fn css(tokens: &[(&str, &str)], page: PageSetup) -> String {
    let tokens: Vec<_> = tokens
        .iter()
        .map(|(n, v)| (n.to_string(), v.to_string()))
        .collect();
    css::stylesheet(&tokens, &page)
}

#[test]
fn invalid_tokens_are_ignored_and_valid_ones_keep_their_order() {
    let out = css(
        &[
            ("link", "#0b57d0"),
            ("x", "red"),
            ("a b", "#000000"),
            ("y", "#12345"),
            ("mark", "#AABBCC"),
        ],
        PageSetup::default(),
    );
    assert!(out.starts_with(":root { --link: #0b57d0; --mark: #AABBCC; }"));
}

#[test]
fn the_page_rule_has_paper_margin_and_optional_numbers() {
    let page = |paper, page_numbers| PageSetup {
        paper,
        margin_mm: 15,
        page_numbers,
    };
    let a4 = css(&[], page(Paper::A4, false));
    assert!(a4.contains("@page { size: A4; margin: 15mm; }"));
    assert!(!a4.contains("counter(page)"));
    let letter = css(&[], page(Paper::Letter, true));
    assert!(letter.contains("size: Letter; margin: 15mm;"));
    assert!(letter.contains("@bottom-center { content: counter(page); }"));
}

#[test]
fn underscore_token_names_survive_and_each_callout_kind_has_a_rule() {
    let out = css(&[("callout_tip", "#1a7f37")], PageSetup::default());
    assert!(out.starts_with(":root { --callout_tip: #1a7f37; }"));
    assert!(out.contains(".callout-tip { --c: var(--callout_tip, "));
    assert!(out.contains(".callout-quote { --c: var(--callout_quote, "));
}

fn fake_env(name: &str) -> Option<std::ffi::OsString> {
    match name {
        "PATH" => Some(std::env::join_paths(["/a", "/b"]).unwrap()),
        other => Some(format!("/root/{other}").into()),
    }
}

#[cfg(windows)]
#[test]
fn edge_comes_before_chrome_and_the_first_existing_wins() {
    let edge = |p: &std::path::Path| p.ends_with("msedge.exe");
    let found = find_browser(fake_env, edge).unwrap();
    assert!(found.starts_with("/root/ProgramFiles(x86)"));
    let chrome = |p: &std::path::Path| p.ends_with("chrome.exe");
    assert!(
        find_browser(fake_env, chrome)
            .unwrap()
            .ends_with("chrome.exe")
    );
    let only_local = |p: &std::path::Path| p.starts_with("/root/LocalAppData") && edge(p);
    assert!(
        find_browser(fake_env, only_local)
            .unwrap()
            .starts_with("/root/LocalAppData")
    );
}

#[cfg(not(windows))]
#[test]
fn path_candidates_are_searched_in_order() {
    let found = find_browser(fake_env, |p| p.ends_with("google-chrome")).unwrap();
    assert_eq!(found, std::path::PathBuf::from("/a/google-chrome"));
    let both = |p: &std::path::Path| p.ends_with("chromium") || p.ends_with("microsoft-edge");
    assert_eq!(
        find_browser(fake_env, both).unwrap(),
        std::path::PathBuf::from("/a/chromium")
    );
}

#[test]
fn no_existing_candidate_gives_none() {
    assert!(find_browser(fake_env, |_| false).is_none());
}

#[test]
fn print_args_carry_the_flags_and_an_encoded_file_url() {
    let args = print_args(
        std::path::Path::new("/tmp/my note.html"),
        std::path::Path::new("/tmp/out.pdf"),
        std::path::Path::new("/tmp/profile"),
    );
    let args: Vec<String> = args
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    for flag in ["--headless", "--disable-gpu", "--no-pdf-header-footer"] {
        assert!(args.contains(&flag.to_string()), "{flag}");
    }
    assert!(args.contains(&"--user-data-dir=/tmp/profile".to_string()));
    assert!(args.contains(&"--print-to-pdf=/tmp/out.pdf".to_string()));
    assert_eq!(args.last().unwrap(), "file:///tmp/my%20note.html");
}

#[test]
fn a_missing_browser_is_an_io_error() {
    let missing = std::path::Path::new("/definitely/not/a/browser");
    let result = print_to_pdf(missing, missing, missing, std::time::Duration::from_secs(1));
    assert!(matches!(result, Err(PdfError::Io(_))));
}

/// Manual: `cargo test -p scriba-core export -- --ignored` on Windows with Edge.
#[test]
#[ignore]
fn prints_the_reference_note_with_the_real_browser() {
    let dir = std::env::temp_dir().join("scriba-pdf-manual");
    std::fs::create_dir_all(&dir).unwrap();
    let (html, pdf) = (dir.join("tudo.html"), dir.join("tudo.pdf"));
    std::fs::write(&html, reference()).unwrap();
    let browser = find_browser(|n| std::env::var_os(n), |p| p.exists()).expect("no browser");
    print_to_pdf(&browser, &html, &pdf, std::time::Duration::from_secs(60)).unwrap();
    println!("{}", pdf.display());
    assert!(std::fs::metadata(&pdf).unwrap().len() > 0);
}
