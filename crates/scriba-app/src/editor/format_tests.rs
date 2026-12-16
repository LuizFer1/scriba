use super::*;

/// `|` é o cursor; `«` e `»` marcam o começo e o fim de uma seleção.
fn buffer(marked: &str) -> Buffer {
    let mut text = String::new();
    let (mut anchor, mut head) = (0, 0);
    for c in marked.chars() {
        match c {
            '|' => (anchor, head) = (text.len(), text.len()),
            '«' => anchor = text.len(),
            '»' => head = text.len(),
            _ => text.push(c),
        }
    }
    let mut buffer = Buffer::new(text);
    buffer.set_selection(anchor, head);
    buffer
}

fn marked(buffer: &Buffer) -> String {
    let mut text = buffer.text().to_owned();
    let selection = buffer.selection();
    if selection.anchor == selection.head {
        text.insert(selection.head, '|');
    } else {
        let range = selection.range();
        text.insert(range.end, '»');
        text.insert(range.start, '«');
    }
    text
}

fn run(from: &str, format: Format) -> String {
    let mut buffer = buffer(from);
    apply(&mut buffer, format);
    marked(&buffer)
}

/// Aplica e confere o resultado; um único desfazer volta ao começo.
#[track_caller]
fn check(from: &str, format: Format, to: &str) {
    let mut buffer = buffer(from);
    let original = buffer.text().to_owned();
    apply(&mut buffer, format);
    assert_eq!(marked(&buffer), to, "{format:?} em {from:?}");
    if buffer.text() != original {
        assert!(buffer.undo());
        assert_eq!(buffer.text(), original, "um passo de desfazer");
    }
}

#[test]
fn bold_wraps_the_selection_and_toggles_off() {
    check("um «dois» três", Format::Bold, "um **«dois»** três");
    check("um **«dois»** três", Format::Bold, "um «dois» três");
    check("um **do|is** três", Format::Bold, "um do|is três");
    check("um «**dois**» três", Format::Bold, "um «dois» três");
    check("um __do|is__", Format::Bold, "um do|is");
}

#[test]
fn a_caret_wraps_the_word_or_opens_an_empty_pair() {
    check("um do|is três", Format::Bold, "um **do|is** três");
    check("um dois|", Format::Italic, "um *dois|*");
    check("um |", Format::Bold, "um **|**");
    check("um **|**", Format::Bold, "um |");
    check("um **|**", Format::Italic, "um ***|***");
    check("um ***|***", Format::Italic, "um **|**");
    check("~~|~~", Format::Strikethrough, "|");
    check("`|`", Format::Code, "|");
}

#[test]
fn italic_and_bold_nest_without_eating_each_other() {
    check("**x|**", Format::Italic, "***x|***");
    check("***x|***", Format::Italic, "**x|**");
    check("***x|***", Format::Bold, "*x|*");
    check("**_x|_**", Format::Italic, "**x|**");
    check("*__x|__*", Format::Italic, "__x|__");
    check("# **Tí|tulo**", Format::Bold, "# Tí|tulo");
    check("* *it|em*", Format::Italic, "* it|em");
}

#[test]
fn highlight_wraps_and_unwraps() {
    check("ver «aqui»", Format::Highlight, "ver ==«aqui»==");
    check("ver ==aq|ui==", Format::Highlight, "ver aq|ui");
    check("==|==", Format::Highlight, "|");
}

#[test]
fn comment_wraps_and_unwraps() {
    check("ver «aqui»", Format::Comment, "ver %%«aqui»%%");
    check("ver %%aq|ui%%", Format::Comment, "ver aq|ui");
    check("%%|%%", Format::Comment, "|");
}

#[test]
fn strikethrough_and_code() {
    check("«a b»", Format::Strikethrough, "~~«a b»~~");
    check("~~a| b~~", Format::Strikethrough, "a| b");
    check("«let x»", Format::Code, "`«let x»`");
    check("`le|t`", Format::Code, "le|t");
    check("«a ` b»", Format::Code, "`` «a ` b» ``");
    check("`` a ` |b ``", Format::Code, "a ` |b");
}

#[test]
fn spaces_stay_outside_and_each_line_gets_its_own_pair() {
    check("a« bb »c", Format::Bold, "a **«bb»** c");
    check("«- um\n- dois»", Format::Bold, "- **«um**\n- **dois»**");
    check("- **«um**\n- **dois»**", Format::Bold, "- «um\n- dois»");
    check("«um\r\n\r\ndois»", Format::Italic, "*«um*\r\n\r\n*dois»*");
    // Parte já em negrito: o resultado é um par só.
    check("«a **b** c»", Format::Bold, "**«a b c»**");
    check("**he«llo** wor»ld", Format::Bold, "**«hello wor»**ld");
}

#[test]
fn a_selection_cutting_through_formatting_takes_it_whole() {
    check("«a **b»c** d", Format::Italic, "*«a **bc**»* d");
    check("[x «y](z) w»", Format::Bold, "**«[x y](z) w»**");
    // Um negrito que passa de uma linha vira um par só.
    check(
        "«**a
b** c»",
        Format::Bold,
        "**«a
b c»**",
    );
}

#[test]
fn escapes_and_literal_asterisks_survive() {
    check(r"**\#a|**", Format::Bold, r"\#a|");
    check(r"*\*a|*", Format::Italic, r"\*a|");
    check(r"~~\~a|~~", Format::Strikethrough, r"\~a|");
    check("~a| b~", Format::Strikethrough, "a| b");
    check(r"[\*a|](u)", Format::Link, r"«\*a»");
    // Asteriscos entre letras não são um par recém-inserido.
    check("2*|*3", Format::Italic, "2**|**3");
}

#[test]
fn code_and_frontmatter_are_left_alone() {
    check("```\nle|t\n```", Format::Bold, "```\nle|t\n```");
    check("---\na: |b\n---\n", Format::Italic, "---\na: |b\n---\n");
    check("```\nle|t\n```", Format::BulletList, "```\nle|t\n```");
}

#[test]
fn links_wrap_the_text_and_unwrap_again() {
    check("ver «aqui»", Format::Link, "ver [aqui](|)");
    check("ver aq|ui", Format::Link, "ver [aqui](|)");
    check("ver |", Format::Link, "ver [|]()");
    check("ver [aq|ui](x.md)", Format::Link, "ver «aqui»");
    check("ver [[no|ta]]", Format::Link, "ver [[no|ta]]");
}

#[test]
fn headings_change_level_and_toggle_off() {
    check("Tí|tulo", Format::Heading(2), "## Tí|tulo");
    check("## Tí|tulo", Format::Heading(3), "### Tí|tulo");
    check("## Tí|tulo", Format::Heading(2), "Tí|tulo");
    check("## Tí|tulo", Format::Heading(0), "Tí|tulo");
    check("- it|em", Format::Heading(1), "# it|em");
    check("> ci|ta", Format::Heading(1), "> # ci|ta");
    check("Tí|tulo\n===\n", Format::Heading(0), "Tí|tulo\n");
    check("Tí|tulo\n---\n", Format::Heading(3), "### Tí|tulo\n");
    check("|", Format::Heading(1), "# |");
}

#[test]
fn lists_replace_each_other_and_toggle_off() {
    check("«um\ndois»", Format::BulletList, "- «um\n- dois»");
    check("- «um\n- dois»", Format::BulletList, "«um\ndois»");
    check("- «um\n- dois»", Format::NumberedList, "1. «um\n2. dois»");
    check(
        "1. «um\n2. dois»",
        Format::TaskList,
        "- [ ] «um\n- [ ] dois»",
    );
    check("- [x] fe|ito", Format::TaskList, "fe|ito");
    check("- [x] fe|ito", Format::BulletList, "- fe|ito");
    // Linhas em branco não ganham marcador; os filhos numeram à parte.
    check(
        "«- a\n\n\t- b\n\t- c\n- d»",
        Format::NumberedList,
        "«1. a\n\n\t1. b\n\t2. c\n2. d»",
    );
    check("|", Format::TaskList, "- [ ] |");
    check("> um|", Format::BulletList, "> - um|");
    check("## Tí|tulo", Format::BulletList, "- Tí|tulo");
}

#[test]
fn quote_adds_and_removes_one_level() {
    check("«um\n\ndois»", Format::Quote, "> «um\n> \n> dois»");
    check("> «um\n> \n> dois»", Format::Quote, "«um\n\ndois»");
    check("> > fun|do", Format::Quote, "> fun|do");
    check("- it|em", Format::Quote, "> - it|em");
}

#[test]
fn code_block_fences_the_lines_and_unfences() {
    check("a\n«b\nc»\nd", Format::CodeBlock, "a\n```\n«b\nc»\n```\nd");
    check("a\n```rust\nb|\n```\nd", Format::CodeBlock, "a\nb|\nd");
    check("~~~\nb|\n~~~", Format::CodeBlock, "b|");
    check("```\nsem| fim", Format::CodeBlock, "sem| fim");
    check("    re|cuo", Format::CodeBlock, "re|cuo");
    check("|", Format::CodeBlock, "```\n|\n```");
    check("a\r\nb|", Format::CodeBlock, "a\r\n```\r\nb|\r\n```");
    check("> co|de", Format::CodeBlock, "> ```\n> co|de\n> ```");
    check("> ```\n> co|de\n> ```", Format::CodeBlock, "> co|de");
    // Uma cerca dentro da seleção pede uma cerca mais longa.
    assert_eq!(
        run("«a\n~~~\n```\nb»", Format::CodeBlock),
        "````\n«a\n~~~\n```\nb»\n````"
    );
}
