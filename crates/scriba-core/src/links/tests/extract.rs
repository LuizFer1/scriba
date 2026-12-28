use super::*;
use crate::frontmatter;

#[test]
fn extracts_every_wikilink_form_with_ranges() {
    let content = "[[Nota]] [[Nota|apelido]] [[Nota#Título]] [[Nota#^b1]] ![[img.png]] [[#Aqui]]";
    assert_eq!(
        targets(content),
        [
            ("Nota".into(), None, None, false),
            ("Nota".into(), None, s("apelido"), false),
            ("Nota".into(), s("Título"), None, false),
            ("Nota".into(), s("^b1"), None, false),
            ("img.png".into(), None, None, true),
            (String::new(), s("Aqui"), None, false),
        ]
    );
    let links = extract(content).links;
    assert_eq!(&content[links[1].range.clone()], "[[Nota|apelido]]");
    assert_eq!(&content[links[1].target_range.clone()], "Nota");
    assert_eq!(&content[links[4].range.clone()], "![[img.png]]");
}

#[test]
fn extracts_markdown_links_to_local_files_only() {
    let content = "[a](Nota.md) [b](pasta/Minha%20Nota.md#sec) [c](<Com Espaço.md>) \
        ![d](img/foto.png) [e](https://x.com/a.md) [f](#local) [g](mailto:a@b.com) [h](site) \
        [**i** `]`](x.md \"título (1)\") [![j](a.png)](b.md) ![k](som.flac)";
    let links = extract(content).links;
    let found: Vec<_> = links.iter().map(|l| l.target.as_str()).collect();
    assert_eq!(
        found,
        [
            "Nota.md",
            "pasta/Minha Nota.md",
            "Com Espaço.md",
            "img/foto.png",
            "x.md",
            "b.md",
            "a.png",
            "som.flac",
        ]
    );
    assert_eq!(
        &content[links[1].target_range.clone()],
        "pasta/Minha%20Nota.md"
    );
    assert_eq!(links[1].fragment, s("sec"));
    assert_eq!(&content[links[2].target_range.clone()], "Com Espaço.md");
    assert!(links[3].embed);
    assert!(links.iter().all(|l| l.kind == LinkKind::Markdown));
}

#[test]
fn ignores_links_in_code_and_escapes() {
    let content = "`[[a]]` e ``x ` [b](b.md)``\n\n```\n[[c]] #nao\n```\n\n    [[d]]\n\n\\[[e]] [[f\ng]] [[]] [[ok]]";
    assert_eq!(targets(content), [("ok".into(), None, None, false)]);
    assert!(tag_names(content).is_empty());
}

#[test]
fn handles_table_escaped_alias_and_crlf() {
    let content = "| [[Nota\\|apelido]] |\r\n|---|\r\n| x |\r\n\r\nfim [[B]] #t\r\n";
    let data = extract(content);
    assert_eq!(data.links[0].target, "Nota");
    assert_eq!(data.links[0].alias, s("apelido"));
    assert_eq!(data.links[1].line, 5);
    assert_eq!(data.links[1].context, "fim [[B]] #t");
    assert_eq!(data.tags[0].name, "t");
}

#[test]
fn extracts_tags() {
    let content = "# Título\n## #dois\n#um texto #área/sub-item_2, (#nao) a#nao \\#nao #123 #y1984 #fim/\n\
        http://x.com/#nao `#nao` [[N #nao]] <span style=\"color: #nao\"> <!-- #nao -->";
    assert_eq!(
        tag_names(content),
        ["dois", "um", "área/sub-item_2", "y1984", "fim"]
    );
    let data = extract("a #ç b");
    assert_eq!(&"a #ç b"[data.tags[0].range.clone()], "#ç");
}

#[test]
fn reads_frontmatter_tags_and_aliases() {
    let inline = "---\ntags: [a, \"b/c\", '#d'] # comentário\naliases: [\"Um, Dois\", Três]\nrel: \"[[Outra]]\"\n---\n#corpo\n";
    let data = extract(inline);
    assert_eq!(data.frontmatter_tags, ["a", "b/c", "d"]);
    assert_eq!(data.aliases, ["Um, Dois", "Três"]);
    assert_eq!(data.links[0].target, "Outra");
    assert_eq!(data.all_tags(), ["a", "b/c", "d", "corpo"]);

    let block = "\u{feff}---\r\ntags:\r\n  - a\r\n\r\n  - \"#b\"\r\naliases:\r\n- Zé\r\nother: 1\r\n---\r\n";
    let data = extract(block);
    assert_eq!(data.frontmatter_tags, ["a", "b"]);
    assert_eq!(data.aliases, ["Zé"]);

    let scalar = "---\ntag: a, b c\nalias: Nome Longo\n---\n";
    let data = extract(scalar);
    assert_eq!(data.frontmatter_tags, ["a", "b", "c"]);
    assert_eq!(data.aliases, ["Nome Longo"]);

    let multiline = "---\ntags: [a,\n  b]\naliases:\n---\n";
    assert_eq!(extract(multiline).frontmatter_tags, ["a", "b"]);
}

#[test]
fn malformed_input_does_not_panic() {
    for content in [
        "",
        "---",
        "---\n",
        "---\ntags: [\n---\n",
        "---\ntags: \"\n---\n",
        "[[",
        "]]",
        "![[",
        "[a](",
        "#",
        "[[a|",
        "[x](%zz%2.md)",
        "[x](%ff.md)",
        "ç[[é]]ã #",
    ] {
        extract(content);
    }
}

#[test]
fn links_inside_comments_are_still_indexed_like_obsidian() {
    let content = "%% [[Oculta]] [m](Outra.md) %%\n[[Visível]]";
    let found: Vec<_> = extract(content)
        .links
        .into_iter()
        .map(|l| l.target)
        .collect();
    assert_eq!(found, ["Oculta", "Outra.md", "Visível"]);
}

fn field_list(content: &str) -> Vec<(String, frontmatter::Value)> {
    extract(content).fields
}

#[test]
fn fields_keep_scalars_and_lists_in_file_order() {
    let content =
        "---\ntitle: Olá\ntags: [a, b]\nitems:\n  - x\n  - y\nempty:\nstatus: ok\n---\ncorpo";
    let scalar = |t: &str| frontmatter::Value::Scalar(t.to_owned());
    let list = |v: &[&str]| frontmatter::Value::List(v.iter().map(|s| (*s).to_owned()).collect());
    assert_eq!(
        field_list(content),
        vec![
            ("title".to_owned(), scalar("Olá")),
            ("tags".to_owned(), list(&["a", "b"])),
            ("items".to_owned(), list(&["x", "y"])),
            ("status".to_owned(), scalar("ok")),
        ]
    );
}

#[test]
fn fields_are_empty_without_readable_frontmatter() {
    assert!(field_list("só texto").is_empty());
    assert!(field_list("---\nlinha solta\n---\ncorpo").is_empty());
}
