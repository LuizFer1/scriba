use super::*;

struct NoHost;
impl Host for NoHost {}

fn html(source: &str) -> String {
    to_html(source, &ExportOptions::default(), &NoHost)
}

#[test]
fn the_document_has_doctype_charset_and_escaped_title() {
    let options = ExportOptions {
        title: Some("A <b> & B".into()),
        include_frontmatter: false,
    };
    let out = to_html("texto", &options, &NoHost);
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
    let out = to_html("---\nmapa:\n  x: <1>\n---\n\ncorpo\n", &options, &NoHost);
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
    let out = to_html(source, &options, &NoHost);
    assert!(out.contains("<table class=\"properties\">"));
    assert!(out.contains("<th>autor</th><td>a &lt;b&gt;</td>"));
    assert!(out.contains("<td>x, y</td>"));
    assert!(out.find("properties").unwrap() < out.find("corpo").unwrap());
}
