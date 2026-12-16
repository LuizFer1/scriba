use super::*;

const FILES: &[(&str, &str)] = &[
    ("Nota x.md", ""),
    ("a/Ideia.md", ""),
    ("b/Ideia.md", ""),
    ("pasta/Nota x.md", ""),
    ("pasta/img.png", ""),
    ("src/Origem.md", ""),
];

fn text(
    from: &str,
    to: &str,
    fragment: Option<&str>,
    alias: Option<&str>,
    format: LinkFormat,
    style: LinkStyle,
) -> String {
    index(FILES).link_text(&p(from), &p(to), fragment, alias, format, style)
}

#[test]
fn each_format_writes_the_expected_text() {
    use LinkFormat::*;
    use LinkStyle::*;
    let t = |to, fragment, alias, format, style| {
        text("src/Origem.md", to, fragment, alias, format, style)
    };
    // Nome único: o nome basta; repetido: o menor sufixo que desempata.
    assert_eq!(
        t("pasta/Nota x.md", None, None, Shortest, Wiki),
        "[[pasta/Nota x]]"
    );
    assert_eq!(t("a/Ideia.md", None, None, Shortest, Wiki), "[[Ideia]]");
    assert_eq!(
        t("pasta/img.png", None, None, Shortest, Wiki),
        "[[img.png]]"
    );
    assert_eq!(
        t("a/Ideia.md", None, None, Relative, Wiki),
        "[[../a/Ideia]]"
    );
    assert_eq!(t("a/Ideia.md", None, None, Absolute, Wiki), "[[a/Ideia]]");
    assert_eq!(
        t(
            "b/Ideia.md",
            Some("Título"),
            Some("apelido"),
            Absolute,
            Wiki
        ),
        "[[b/Ideia#Título|apelido]]"
    );
    assert_eq!(
        t("a/Ideia.md", None, None, Shortest, Markdown),
        "[Ideia](Ideia.md)"
    );
    assert_eq!(
        t(
            "pasta/Nota x.md",
            Some("Um título"),
            Some("ver"),
            Relative,
            Markdown
        ),
        "[ver](../pasta/Nota%20x.md#Um%20título)"
    );
    assert_eq!(
        t("pasta/img.png", None, None, Absolute, Markdown),
        "[img](pasta/img.png)"
    );
}

#[test]
fn a_written_link_resolves_back_to_its_target() {
    let vault = index(FILES);
    for (from, _) in FILES.iter().filter(|(path, _)| p(path).is_note()) {
        for (to, _) in FILES {
            for format in [
                LinkFormat::Shortest,
                LinkFormat::Relative,
                LinkFormat::Absolute,
            ] {
                for style in [LinkStyle::Wiki, LinkStyle::Markdown] {
                    let link = vault.link_text(&p(from), &p(to), None, None, format, style);
                    let found = extract(&link).links;
                    let target = &found[0].target;
                    let kind = found[0].kind;
                    assert_eq!(
                        vault.resolve(&p(from), target, kind),
                        Some(p(to)),
                        "{from} -> {to}: {link}"
                    );
                }
            }
        }
    }
}

#[test]
fn relative_markdown_matches_obsidian() {
    let link = text(
        "src/Origem.md",
        "pasta/Nota x.md",
        None,
        Some("Nota x"),
        LinkFormat::Relative,
        LinkStyle::Markdown,
    );
    assert_eq!(link, "[Nota x](../pasta/Nota%20x.md)");
}

#[test]
fn writes_new_links_in_both_styles() {
    assert_eq!(
        write_new_link("Nova nota", LinkStyle::Wiki),
        "[[Nova nota]]"
    );
    assert_eq!(
        write_new_link("Nova nota", LinkStyle::Markdown),
        "[Nova nota](Nova%20nota.md)"
    );
}
