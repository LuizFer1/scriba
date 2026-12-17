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
