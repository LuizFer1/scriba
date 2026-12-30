use super::*;

fn shown(source: &str, revealed: bool) -> Vec<String> {
    analyze(source)
        .iter()
        .map(|block| DisplayText::build(source, block, revealed).text)
        .collect()
}

fn styles(source: &str) -> Vec<(String, InlineStyle)> {
    analyze(source)
        .iter()
        .flat_map(|block| block.segments.clone())
        .filter(|segment| segment.role == Role::Content)
        .map(|segment| (source[segment.range].to_owned(), segment.style))
        .collect()
}

#[test]
fn a_revealed_item_can_start_after_its_marker() {
    let source = "- um **dois**\n";
    let unit = &units(source)[0];
    let from = unit.range.start + unit.prefix_len(source);
    let shown = DisplayText::for_unit_revealed_from(source, unit, from);
    assert_eq!(shown.text, "um **dois**");
    assert_eq!(shown.to_source(0), from);
    assert_eq!(shown.to_display(0), 0);
}

#[test]
fn reference_links_are_links() {
    let source = "[usa][ref] e [Ref][] e [ref]\n\n| [t][ref] |\n|---|\n\n[ref]: http://x \"t\"\n";
    let units = units(source);
    let targets: Vec<_> = units[0].links.iter().map(|l| l.target.as_str()).collect();
    assert_eq!(targets, ["http://x", "http://x", "http://x"]);
    assert_eq!(
        DisplayText::for_unit(source, &units[0], false).text,
        "usa e Ref e ref"
    );
    let table = units
        .iter()
        .find(|unit| unit.kind == UnitKind::Table)
        .expect("tabela");
    let cell = &super::table(source, table).expect("células").rows[0][0];
    assert_eq!(cell.links.len(), 1, "na célula");
}

/// Documentos variados para as invariantes de cobertura.
const DOCUMENTS: &[&str] = &[
    "",
    "\n",
    "\n\n\n",
    "a",
    "a\n",
    "# Título\n\ntexto **forte**\n",
    "linha um\nlinha dois\n",
    "- [ ] a fazer\n- [x] feita\n- \n- [ ] \n",
    "- **negrito** e [[Link]]\n  continua\n    - filho\n\n      parágrafo do filho\n",
    "1. um\n2) dois\n10. dez\n",
    "> citação\n> segue\n>\n> - item\n\n> > dentro\n",
    "```rust\nfn main() {}\n\n```\n",
    "```\n",
    "    indentado\n    mais\n\ntexto",
    "| a | **b** |\n|:--|--:|\n| 1 | `2` |\n\nfim",
    "---\ntitle: x\n---\n\n# h\n",
    "Título\n===\n\n---\n***\n- - -\n",
    "![[nota]]\n\n![img](a/b.png) texto\n",
    "[ref]: http://x \"t\"\n\n[usa][ref]\n\n<div>\nhtml\n</div>\n",
    "nota[^1]\n\n[^1]: rodapé\n",
    "## com cerquilha ##\n#\n##### \n",
    "a  \nb\\\nc &amp; \\* d\n",
    "- a\n\n  ```sh\n  ls\n  ```\n",
    "> ```\n> x\n> ```\n",
    "á é í ó ú ç ã 中文 👍🏽 e\u{301}\n",
    "   \n\t\n  texto   \n",
];

fn crlf(source: &str) -> String {
    source.replace('\n', "\r\n")
}

/// Posições em que o cursor pode ficar: todo limite de caractere, menos o
/// meio de um `\r\n`.
fn caret_offsets(source: &str) -> impl Iterator<Item = usize> + '_ {
    (0..=source.len()).filter(|&offset| {
        source.is_char_boundary(offset)
            && !(offset > 0
                && source.as_bytes()[offset - 1] == b'\r'
                && source.as_bytes().get(offset) == Some(&b'\n'))
    })
}

fn check_tiling(source: &str) {
    let units = units(source);
    assert!(!units.is_empty(), "sem unidades: {source:?}");
    let mut cursor = 0;
    for (ix, unit) in units.iter().enumerate() {
        assert_eq!(
            unit.range.start, cursor,
            "buraco antes de {ix} em {source:?}"
        );
        assert!(
            unit.range.end > unit.range.start || ix + 1 == units.len(),
            "unidade vazia no meio de {source:?}"
        );
        cursor = unit.range.end;
        let mut inside = unit.range.start;
        for segment in &unit.segments {
            assert_eq!(segment.range.start, inside, "{unit:?} em {source:?}");
            inside = segment.range.end;
        }
        assert_eq!(inside, unit.range.end, "{unit:?} em {source:?}");
    }
    assert_eq!(cursor, source.len(), "sobrou texto em {source:?}");

    for offset in caret_offsets(source) {
        let ix = unit_at(&units, offset);
        let unit = &units[ix];
        let body = unit.body(source);
        assert!(
            body.start <= offset && offset <= body.end,
            "{offset} fora de {body:?} em {source:?}"
        );
        let shown = DisplayText::for_unit(source, unit, true);
        assert_eq!(
            shown.text,
            source[body.clone()].replace('\r', ""),
            "{source:?}"
        );
        let display = shown.to_display(offset);
        assert!(shown.text.is_char_boundary(display));
        assert_eq!(shown.to_source(display), offset, "{unit:?} em {source:?}");

        let hidden = DisplayText::for_unit(source, unit, false);
        let display = hidden.to_display(offset);
        assert!(hidden.text.is_char_boundary(display), "{source:?}");
        assert!(!hidden.text.contains('\r'));
    }
    for unit in &units {
        let hidden = DisplayText::for_unit(source, unit, false);
        for (display, _) in hidden.text.char_indices() {
            let back = hidden.to_source(display);
            assert!(unit.range.contains(&back) && source.is_char_boundary(back));
        }
    }
}

/// Os nomes que os testes dizem conhecer.
const NAMES: &[&str] = &["due", "priority", "dependsOn", "id"];

fn fields(source: &str) -> Vec<(String, String, String)> {
    let unit = &units(source)[0];
    inline_fields(source, unit, NAMES)
        .into_iter()
        .map(|field| (field.name, field.value, source[field.range].to_owned()))
        .collect()
}

#[test]
fn finds_dataview_fields_in_task_lines() {
    let source = "- [ ] ligar [due:: 2026-12-15] (Priority:: high) [dependsOn:: a, b] fim\n";
    assert_eq!(
        fields(source),
        [
            ("due", "2026-12-15", "[due:: 2026-12-15]"),
            ("Priority", "high", "(Priority:: high)"),
            ("dependsOn", "a, b", "[dependsOn:: a, b]"),
        ]
        .map(|(a, b, c)| (a.to_owned(), b.to_owned(), c.to_owned()))
    );
    for other in [
        "texto [due:: 2026-12-15]\n",
        "- item [due:: 2026-12-15]\n",
        "- [ ] `[due:: 2026-12-15]`\n",
        "- [ ] \\[due:: 2026-12-15]\n",
        "- [ ] [[due:: x]]\n",
        "- [ ] [outro:: x] [due: x] [due:: x\n",
    ] {
        assert!(fields(other).is_empty(), "{other:?}");
    }
}

#[test]
fn a_field_nobody_knows_is_shown_as_written() {
    let source = "- [ ] pagar [due:: 2026-12-15]";
    let unit = &units(source)[0];
    assert!(inline_fields(source, unit, &[]).is_empty());
    assert_eq!(
        DisplayText::for_unit(source, unit, false).text,
        "pagar [due:: 2026-12-15]"
    );
}

#[test]
fn chips_replace_fields_and_map_to_their_edges() {
    let source = "- [ ] ação [due:: 2026-12-15] fim";
    let unit = &units(source)[0];
    let field = inline_fields(source, unit, NAMES)[0].range.clone();
    let shown = DisplayText::for_unit_with_chips(
        source,
        unit,
        &[(field.clone(), "d 15".to_owned())],
        false,
    );
    assert_eq!(shown.text, "ação d 15 fim");
    let start = "ação ".len();
    // A etiqueta é um trecho só dela, sem engolir o texto em volta.
    assert!(shown.runs.iter().any(|run| run.range == (start..start + 4)));
    assert_eq!(shown.to_display(field.start), start);
    assert_eq!(shown.to_display(field.start + 5), start + 4);
    assert_eq!(shown.to_display(field.end), start + 4);
    assert_eq!(shown.to_source(start), field.start);
    assert_eq!(shown.to_source(start + 1), field.start);
    assert_eq!(shown.to_source(start + 3), field.end);
    assert_eq!(shown.to_source(start + 4), field.end);
    assert_eq!(shown.to_source(shown.text.len()), source.len());
    // Um campo no começo ou no fim da linha também.
    let source = "- [ ] [id:: x]";
    let unit = &units(source)[0];
    let field = inline_fields(source, unit, NAMES)[0].range.clone();
    let shown =
        DisplayText::for_unit_with_chips(source, unit, &[(field.clone(), "x".to_owned())], false);
    assert_eq!(shown.text, "x");
    assert_eq!(shown.to_source(0), field.start);
    assert_eq!(shown.to_source(1), field.end);
}

#[test]
fn reading_hides_comments_on_lines_with_chips_and_skips_fields_inside_them() {
    let source = "- [ ] pagar %%conta 1234%% [due:: 2026-12-20]";
    let unit = &units(source)[0];
    let fields = inline_fields(source, unit, NAMES);
    assert_eq!(fields.len(), 1);
    let field = fields[0].range.clone();
    let chips = [(field, "d 20".to_owned())];
    let shown = DisplayText::for_unit_with_chips(source, unit, &chips, true);
    assert_eq!(shown.text, "pagar  d 20");
    let source = "- [ ] a %%[due:: 2026-12-20]%% b";
    assert!(inline_fields(source, &units(source)[0], NAMES).is_empty());
}

#[test]
fn compares_iso_dates() {
    assert!(is_past("2026-12-09", "2026-12-10"));
    assert!(!is_past("2026-12-10", "2026-12-10"));
    assert!(!is_past("2027-01-01", "2026-12-10"));
    assert!(!is_past("amanhã", "2026-12-10"));
    assert!(!is_past("2026-12-09", ""));
}

#[test]
fn prefix_covers_indent_and_markers() {
    let source =
        "- [ ] **x**\n  1. um\n\n> - na citação\n\ntexto\n\n## dois\n\n> ###  três\n\n#tag\n===\n";
    let prefixes: Vec<&str> = units(source)
        .iter()
        .filter(|unit| !unit.body(source).is_empty())
        .map(|unit| &source[unit.range.start..][..unit.prefix_len(source)])
        .collect();
    assert_eq!(
        prefixes,
        ["- [ ] ", "  1. ", "> - ", "", "## ", "> ###  ", ""]
    );
}

#[test]
fn units_tile_every_document() {
    for source in DOCUMENTS {
        check_tiling(source);
        check_tiling(&crlf(source));
    }
}

#[test]
fn units_tile_random_documents() {
    const PIECES: &[&str] = &[
        "a", " ", "  ", "\n", "\n", "\r\n", "#", "-", "- ", "* ", "1. ", "> ", "[", "]", "(", ")",
        "**", "*", "_", "`", "```", "~~", "|", "---", "[ ] ", "[x]", "!", "[[", "]]", "<", ">",
        "\\", "ç", "👍", "\t", "=", ":", "^",
    ];
    let mut state = 0x2545_f491_4f6c_dd1du64;
    let mut next = move |bound: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % bound as u64) as usize
    };
    for _ in 0..4000 {
        let source: String = (0..next(40)).map(|_| PIECES[next(PIECES.len())]).collect();
        check_tiling(&source);
    }
}

fn unit_texts(source: &str) -> Vec<String> {
    units(source)
        .iter()
        .map(|unit| DisplayText::for_unit(source, unit, false).text)
        .collect()
}

#[test]
fn keeps_blank_lines_and_the_final_empty_line() {
    assert_eq!(unit_texts("a\n\nb\n"), ["a", "", "b", ""]);
    assert_eq!(units("a\n\nb\n")[1].kind, UnitKind::Blank);
    assert_eq!(units("")[0].kind, UnitKind::Blank);
}

#[test]
fn tight_list_items_keep_inline_styles() {
    let source = "- **negrito** e [[Nota]]\n";
    let unit = &units(source)[0];
    let shown = DisplayText::for_unit(source, unit, false);
    assert_eq!(shown.text, "negrito e Nota");
    assert!(shown.runs[0].style.bold);
    assert!(shown.runs.iter().any(|run| run.style.wikilink));
}

#[test]
fn list_and_quote_prefixes_become_unit_metadata() {
    let source = "- um\n  - [x] dois\n3. três\n> citado\n- \n";
    let units = units(source);
    assert_eq!(units[0].marker, Some(ListMarker::Bullet));
    assert_eq!((units[0].list_depth, units[0].quote_depth), (1, 0));
    assert_eq!(units[1].list_depth, 2);
    let state = source.find('x').expect("marcador");
    assert_eq!(
        units[1].marker,
        Some(ListMarker::Task {
            done: true,
            state: state..state + 1
        })
    );
    assert_eq!(units[2].marker, Some(ListMarker::Ordered("3.".to_owned())));
    let quoted = units
        .iter()
        .find(|unit| unit.quote_depth == 1)
        .expect("citação");
    assert_eq!(DisplayText::for_unit(source, quoted, false).text, "citado");
    let empty = &units[units.len() - 2];
    assert_eq!(empty.marker, Some(ListMarker::Bullet), "item recém-aberto");
}

#[test]
fn code_unit_hides_fences_and_the_last_newline() {
    let source = "```rust\nlet a = 1;\n```\n";
    let unit = &units(source)[0];
    assert!(matches!(unit.kind, UnitKind::Code { .. }));
    assert_eq!(
        DisplayText::for_unit(source, unit, false).text,
        "let a = 1;"
    );
    assert_eq!(
        DisplayText::for_unit(source, unit, true).text,
        "```rust\nlet a = 1;\n```"
    );
}

#[test]
fn classifies_tables_frontmatter_and_rules() {
    let source = "---\na: 1\n---\n\n| a |\n|---|\n| 1 |\n\n---\n";
    let kinds: Vec<_> = units(source).into_iter().map(|unit| unit.kind).collect();
    assert_eq!(kinds[0], UnitKind::Frontmatter);
    assert!(kinds.contains(&UnitKind::Table));
    assert!(kinds.contains(&UnitKind::Rule));
}

#[test]
fn reads_table_cells_with_source_offsets() {
    let source = "> | a | **b** |\n> |:--|--:|\n> | 1 | 2 |\n";
    let unit = &units(source)[0];
    assert_eq!(unit.kind, UnitKind::Table);
    let table = table(source, unit).expect("tabela");
    assert_eq!(table.aligns, [ColumnAlign::Left, ColumnAlign::Right]);
    let texts: Vec<Vec<String>> = table
        .rows
        .iter()
        .map(|row| {
            row.iter()
                .map(|cell| DisplayText::build(source, cell, false).text)
                .collect()
        })
        .collect();
    assert_eq!(texts, [["a", "b"], ["1", "2"]]);
    let bold = &table.rows[0][1];
    let shown = DisplayText::build(source, bold, false);
    assert_eq!(shown.to_source(0), source.find('b').expect("b"));
}

#[test]
fn reports_links_with_their_targets() {
    let source = "[site](http://x) [[Nota|apelido]] [[Outra]]\n";
    let links = &units(source)[0].links;
    assert_eq!(links.len(), 3);
    assert_eq!(
        (links[0].target.as_str(), links[0].wiki),
        ("http://x", false)
    );
    assert_eq!((links[1].target.as_str(), links[1].wiki), ("Nota", true));
    assert_eq!(&source[links[2].range.clone()], "[[Outra]]");
}

#[test]
fn a_file_alone_in_its_line_is_a_unit_of_its_own() {
    let texts = |source: &str| -> Vec<(String, bool)> {
        let found = units(source);
        let of = |unit: &Unit| {
            let media = unit.is_media_only(source);
            (source[unit.range.clone()].to_owned(), media)
        };
        found.iter().map(of).collect()
    };
    let is = |text: &str, media| (text.to_owned(), media);
    let source = "um **dois**\n![[a.flac]]\n![[b.wav|B]]\ntrês";
    let wanted = [
        is("um **dois**\n", false),
        is("![[a.flac]]\n", true),
        is("![[b.wav|B]]\n", true),
        is("três", false),
    ];
    assert_eq!(texts(source), wanted);
    // A quebra que separa as unidades não aparece no texto.
    let first = &units(source)[0];
    let content = first
        .segments
        .iter()
        .filter(|one| one.role == Role::Content);
    let content: String = content.map(|one| &source[one.range.clone()]).collect();
    assert_eq!(content, "um dois");

    let list = "- item\n  ![[a.flac]]\n";
    let found = units(list);
    assert!(found[0].marker.is_some() && found[1].marker.is_none());
    assert_eq!(
        (found[1].list_depth, found[1].is_media_only(list)),
        (1, true)
    );

    // No meio da frase, e as imagens, ficam onde estão.
    for whole in [
        "um\n![[a.flac]] dois",
        "um\n![[foto.png]]",
        "um\n![x](a.flac)",
    ] {
        assert_eq!(texts(whole), [is(whole, false)]);
    }
}

#[test]
fn images_and_embeds_become_one_object_when_hidden() {
    let source = "antes ![alt](a.png) depois\n\n![[nota]]\n";
    let units = units(source);
    let mixed = DisplayText::for_unit(source, &units[0], false);
    assert_eq!(mixed.text, "antes \u{FFFC} depois");
    assert_eq!(units[0].images[0].target, "a.png");
    assert_eq!(units[0].images[0].alt, "alt");
    assert!(!units[0].images[0].embed);
    assert!(!units[0].is_media_only(source));
    let after = source.find(" depois").expect("depois");
    assert_eq!(mixed.to_source(6 + 3), after);
    assert_eq!(mixed.to_display(after), 6 + 3);

    let embed = &units[2];
    assert!(embed.is_media_only(source));
    assert!(embed.images[0].embed);
    assert_eq!(embed.images[0].target, "nota");
}

#[test]
fn segments_cover_each_block_without_gaps() {
    let source = "# Título\n\nUm **negrito** e *itálico* com `código`.\n\n- [ ] tarefa [[Nota|apelido]]\n- item ~~riscado~~\n\n> citação com [link](http://x)\n\n```rust\nfn main() {}\n```\n\n---\n";
    for block in analyze(source) {
        let mut cursor = block.range.start;
        for segment in &block.segments {
            assert_eq!(segment.range.start, cursor, "buraco em {block:?}");
            assert!(segment.range.end > segment.range.start);
            cursor = segment.range.end;
        }
        assert_eq!(cursor, block.range.end, "bloco incompleto: {block:?}");
    }
}

#[test]
fn hides_inline_markers_when_not_revealed() {
    let source = "Um **negrito**, *itálico*, ~~riscado~~ e `código`.";
    assert_eq!(
        shown(source, false),
        ["Um negrito, itálico, riscado e código."]
    );
    assert_eq!(shown(source, true), [source]);
}

#[test]
fn carries_nested_styles() {
    let found = styles("a ***b*** `c`");
    let bold_italic = InlineStyle {
        bold: true,
        italic: true,
        ..Default::default()
    };
    let code = InlineStyle {
        code: true,
        ..Default::default()
    };
    assert_eq!(
        found,
        [
            ("a ".to_owned(), InlineStyle::default()),
            ("b".to_owned(), bold_italic),
            (" ".to_owned(), InlineStyle::default()),
            ("c".to_owned(), code),
        ]
    );
}

#[test]
fn heading_hides_hashes_and_keeps_level() {
    let source = "## Seção dois\n\ntexto\n";
    let blocks = analyze(source);
    assert_eq!(blocks[0].kind, BlockKind::Heading(2));
    assert_eq!(shown(source, false), ["Seção dois", "texto"]);
    assert_eq!(shown(source, true), ["## Seção dois", "texto"]);
}

#[test]
fn links_show_only_their_text() {
    let source = "Veja [o site](https://exemplo.com) e [[Nota]] e [[Outra nota|apelido]].";
    assert_eq!(shown(source, false), ["Veja o site e Nota e apelido."]);
    let found = styles(source);
    assert!(
        found
            .iter()
            .any(|(text, style)| text == "o site" && style.link && !style.wikilink)
    );
    assert!(
        found
            .iter()
            .any(|(text, style)| text == "Nota" && style.wikilink)
    );
    assert!(
        found
            .iter()
            .any(|(text, style)| text == "apelido" && style.wikilink)
    );
}

#[test]
fn list_items_report_containers_and_tasks() {
    let source = "- [ ] a fazer\n- [x] feita\n1. numerada\n\n> - dentro de citação\n";
    let blocks = analyze(source);
    let containers: Vec<_> = blocks
        .iter()
        .map(|block| block.containers.clone())
        .collect();
    assert_eq!(
        containers,
        [
            vec![Container::ListItem {
                ordered: false,
                task: Some(false)
            }],
            vec![Container::ListItem {
                ordered: false,
                task: Some(true)
            }],
            vec![Container::ListItem {
                ordered: true,
                task: None
            }],
            vec![
                Container::Quote,
                Container::ListItem {
                    ordered: false,
                    task: None
                }
            ],
        ]
    );
    assert_eq!(
        shown(source, false),
        ["a fazer", "feita", "numerada", "dentro de citação"]
    );
}

#[test]
fn code_block_hides_fences_and_keeps_language() {
    let source = "```rust\nfn main() {}\n```\n";
    let blocks = analyze(source);
    assert_eq!(
        blocks[0].kind,
        BlockKind::CodeBlock {
            language: Some("rust".to_owned())
        }
    );
    assert_eq!(shown(source, false), ["fn main() {}\n"]);
    assert_eq!(shown(source, true), ["```rust\nfn main() {}\n```"]);
}

#[test]
fn tables_stay_as_raw_source() {
    let source = "| a | b |\n|---|---|\n| 1 | 2 |\n\ndepois\n";
    let blocks = analyze(source);
    assert_eq!(blocks[0].kind, BlockKind::Raw);
    assert_eq!(
        shown(source, false),
        ["| a | b |\n|---|---|\n| 1 | 2 |", "depois"]
    );
}

#[test]
fn maps_offsets_between_source_and_display() {
    let source = "a **bc** d";
    let block = &analyze(source)[0];
    let hidden = DisplayText::build(source, block, false);
    assert_eq!(hidden.text, "a bc d");
    // origem: a=0 ' '=1 *=2 *=3 b=4 c=5 *=6 *=7 ' '=8 d=9
    assert_eq!(hidden.to_display(0), 0);
    assert_eq!(hidden.to_display(2), 2, "dentro do marcador de abertura");
    assert_eq!(hidden.to_display(4), 2);
    assert_eq!(hidden.to_display(5), 3);
    assert_eq!(hidden.to_display(7), 4, "dentro do marcador de fechamento");
    assert_eq!(hidden.to_display(10), 6);
    assert_eq!(hidden.to_source(2), 4, "borda fica do lado do conteúdo");
    assert_eq!(hidden.to_source(3), 5);
    assert_eq!(hidden.to_source(6), 10);

    let revealed = DisplayText::build(source, block, true);
    for offset in 0..=source.len() {
        assert_eq!(revealed.to_display(offset), offset);
        assert_eq!(revealed.to_source(offset), offset);
    }
}

#[test]
fn display_offsets_round_trip_through_source() {
    let source = "Título com **negrito** e [link](http://x) e `código` — ação";
    let block = &analyze(source)[0];
    let hidden = DisplayText::build(source, block, false);
    for (offset, _) in hidden.text.char_indices() {
        assert_eq!(hidden.to_display(hidden.to_source(offset)), offset);
    }
}

#[test]
fn spans_report_the_markers_around_nested_formatting() {
    let source = "a **b `c` d** *_e_* ~~f~~ [g](h) [[i|j]] `` k `` []()";
    let found: Vec<_> = inline_spans(source)
        .into_iter()
        .map(|span| (span.kind, &source[span.range], &source[span.content]))
        .collect();
    assert_eq!(
        found,
        [
            (SpanKind::Code, "`c`", "c"),
            (SpanKind::Bold, "**b `c` d**", "b `c` d"),
            (SpanKind::Italic, "_e_", "e"),
            (SpanKind::Italic, "*_e_*", "_e_"),
            (SpanKind::Strikethrough, "~~f~~", "f"),
            (SpanKind::Link, "[g](h)", "g"),
            (SpanKind::WikiLink, "[[i|j]]", "j"),
            (SpanKind::Code, "`` k ``", "k"),
            (SpanKind::Link, "[]()", ""),
        ]
    );
}

#[test]
fn the_code_of_a_block_leaves_the_fences_and_the_markers_around_it() {
    for source in [
        "```\na\n\n  b\n```\n",
        "~~~rust\na\n\n  b\n~~~",
        "```\r\na\r\n\r\n  b\r\n```\r\n",
        "> [!note] Título\n> ```\n> a\n>\n>   b\n> ```\n",
        "- ```\n  a\n\n    b\n  ```\n",
        "```\na\n\n  b\n",
    ] {
        let units = units(source);
        let code = units
            .iter()
            .find(|unit| matches!(unit.kind, UnitKind::Code { .. }))
            .expect(source);
        assert_eq!(code.code(source), "a\n\n  b\n", "{source:?}");
    }
    for source in ["```\n```\n", "```\n", "```"] {
        assert_eq!(units(source)[0].code(source), "", "{source:?}");
    }
}
