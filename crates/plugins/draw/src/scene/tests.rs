//! Em `tests/files`, os `real-*` vieram de outros repositórios (ver
//! `LICENSES.txt`). Os outros foram montados no formato do excalidraw.com e do
//! plugin do Obsidian; o compactado, com o `lz-string` 1.5.0.

use serde_json::json;

use super::*;

const SITE: &str = include_str!("../../tests/files/site.excalidraw");
const PLAIN: &str = include_str!("../../tests/files/plain.excalidraw.md");
const PACKED: &str = include_str!("../../tests/files/compressed.excalidraw.md");
const ALL: [&str; 3] = [SITE, PLAIN, PACKED];
const REAL_SITE: &str = include_str!("../../tests/files/real-site.excalidraw");
const REAL_PLAIN: &str = include_str!("../../tests/files/real-plain.excalidraw.md");
const REAL_PACKED: &str = include_str!("../../tests/files/real-compressed.excalidraw.md");

const STAMP: Stamp = Stamp {
    updated: 1_766_800_000_000,
    nonce: 7,
};

fn read(file: &str) -> Scene {
    Scene::read(file).unwrap()
}

fn element<'a>(scene: &'a mut Scene, id: &str) -> &'a mut Element {
    scene.elements.iter_mut().find(|one| one.id == id).unwrap()
}

/// Lê, muda, grava.
fn edit(file: &str, change: impl FnOnce(&mut Scene)) -> String {
    let mut scene = read(file);
    change(&mut scene);
    scene.write(file, STAMP).unwrap()
}

/// O JSON da cena, descompactado se preciso.
fn json_of(file: &str) -> String {
    Source::open(split_bom(file).1).unwrap().json.into_owned()
}

/// O arquivo como veio, com as quebras do Windows e com a marca no começo.
fn variants(file: &str) -> [String; 3] {
    [
        file.to_owned(),
        file.replace('\n', "\r\n"),
        format!("\u{feff}{file}"),
    ]
}

/// Uma edição não mistura as quebras de linha nem perde a marca.
fn assert_same_shape(file: &str, new: &str) {
    assert_eq!(new.starts_with('\u{feff}'), file.starts_with('\u{feff}'));
    if file.contains("\r\n") {
        assert!(!new.replace("\r\n", "").contains('\n'), "{new:?}");
    }
}

/// As linhas que mudaram entre dois textos com o mesmo número de linhas.
fn changed_lines<'a>(old: &str, new: &'a str) -> Vec<&'a str> {
    assert_eq!(old.lines().count(), new.lines().count(), "{new}");
    old.lines()
        .zip(new.lines())
        .filter(|(old, new)| old != new)
        .map(|(_, new)| new.trim())
        .collect()
}

fn outside_the_block(file: &str) -> (&str, &str) {
    let block = Block::find(file).unwrap();
    (&file[..block.body.start], &file[block.body.end..])
}

#[test]
fn both_formats_are_read() {
    for file in ALL {
        let scene = read(file);
        let kinds: Vec<Kind> = scene.elements.iter().map(|one| one.kind).collect();
        use Kind::*;
        assert_eq!(
            kinds,
            [Rectangle, Text, Arrow, Freedraw, Text, Unknown, Image]
        );
        let first = &scene.elements[0];
        assert_eq!((first.x, first.width), (100.25, 240.));
        assert_eq!(first.fill_style, "hachure");
        assert_eq!(first.group_ids, ["grupo1"]);
        assert_eq!(first.bound_elements.len(), 2);
        assert_eq!(scene.app_state["gridSize"], json!(20));
    }
    assert_eq!(read(SITE).files.len(), 1);
    assert_eq!(read(PLAIN).embedded["a1b2c3d4e5"], "[[imagem.png]]");
    assert_eq!(read(PLAIN).elements, read(PACKED).elements);
}

#[test]
fn writing_without_changes_gives_the_same_bytes() {
    for file in ALL {
        for file in variants(file) {
            assert_eq!(read(&file).write(&file, STAMP).unwrap(), file);
        }
    }
}

#[test]
fn moving_an_element_changes_only_its_fields() {
    let moved = |scene: &mut Scene| element(scene, "Rc3fQm9aTz").x += 10.;
    let expected = [
        "\"x\": 110.25,",
        "\"version\": 8,",
        "\"versionNonce\": ",
        "\"updated\": 1766800000000,",
    ];
    for file in ALL.iter().flat_map(|file| variants(file)) {
        let new = edit(&file, moved);
        assert_same_shape(&file, &new);
        let (old, now) = (json_of(&file), json_of(&new));
        let lines = changed_lines(&old, &now);
        assert_eq!(lines.len(), expected.len(), "{lines:?}");
        for (line, start) in lines.iter().zip(expected) {
            assert!(line.starts_with(start), "{line}");
        }
        // Na nota, nada fora da cerca muda.
        if Block::find(&file).is_some() {
            assert_eq!(outside_the_block(&new), outside_the_block(&file));
        }
    }
    // Compactado continua compactado.
    for file in variants(PACKED) {
        let new = edit(&file, moved);
        let body = new[Block::find(&new).unwrap().body].replace("\r\n", "\n");
        assert!(body.lines().all(|line| line.len() <= 256), "{body}");
        assert!(body.contains("\n\n"), "{body}");
    }
}

#[test]
fn files_from_other_programs_keep_their_bytes() {
    for file in [REAL_SITE, REAL_PLAIN, REAL_PACKED] {
        let mut scene = read(file);
        assert_eq!(scene.write(file, STAMP).unwrap(), file);
        scene.elements[0].x += 10.;
        let new = scene.write(file, STAMP).unwrap();
        let (old, now) = (json_of(file), json_of(&new));
        let lines = changed_lines(&old, &now);
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(lines[0].starts_with("\"x\": "), "{lines:?}");
        if Block::find(file).is_some() {
            assert_eq!(outside_the_block(&new), outside_the_block(file));
        }
    }
}

/// É o que garante que o plugin do Obsidian lê o que o Scriba grava.
#[test]
fn compressing_gives_what_lz_string_gives() {
    for file in [PACKED, REAL_PACKED] {
        let block = Block::find(file).unwrap();
        let written = block.encode(file, &json_of(file));
        assert_eq!(written, file[block.body]);
    }
}

#[test]
fn a_second_write_does_not_bump_again() {
    let mut scene = read(SITE);
    element(&mut scene, "Rc3fQm9aTz").x = 50.;
    let first = scene.write(SITE, STAMP).unwrap();
    assert!(first.contains("\"x\": 50,"), "{first}");
    assert_eq!(scene.write(&first, STAMP).unwrap(), first);
    // Uma conta que não dá número redondo também volta igual.
    element(&mut scene, "Rc3fQm9aTz").x = 0.1 + 0.2;
    let third = scene.write(&first, STAMP).unwrap();
    assert_eq!(scene.write(&third, STAMP).unwrap(), third);
}

#[test]
fn moving_back_gives_the_same_numbers() {
    let moved = edit(SITE, |scene| element(scene, "Ar55bNm2").x += 3.);
    let back = edit(&moved, |scene| element(scene, "Ar55bNm2").x -= 3.);
    assert!(back.contains("\"x\": 345,"), "{back}");
    assert!(back.contains("180.6253"), "{back}");
}

#[test]
fn unknown_types_and_fields_survive_an_edit() {
    for file in ALL {
        let new = edit(file, |scene| {
            element(scene, "Hg77zzKp").y += 1.;
            element(scene, "Im44pQrs").opacity = 40.;
        });
        let json = json_of(&new);
        for kept in [
            "\"hologram\"",
            "\"glow\"",
            "\"radius\": 12.5",
            "\"spin\": 0.1",
            // Um inteiro que não cabe em 64 bits não é reescrito.
            "123456789012345678901234567890",
        ] {
            assert!(json.contains(kept), "{kept} sumiu: {json}");
        }
        assert_eq!(element(&mut read(&new), "Hg77zzKp").y, 61.);
    }
}

#[test]
fn null_and_odd_values_read_as_the_default_and_stay() {
    let file = r##"{"elements":[{"id":"a","type":"rectangle","x":null,"strokeWidth":"grosso","groupIds":null,"boundElements":null,"link":null,"y":5}]}"##;
    let mut scene = read(file);
    let one = &scene.elements[0];
    assert_eq!((one.x, one.y, one.stroke_width), (0., 5., 2.));
    assert!(one.group_ids.is_empty() && one.link.is_none());
    scene.elements[0].y = 6.;
    let new = scene.write(file, STAMP).unwrap();
    // Numa linha só continua numa linha só; o que faltava entra no fim.
    assert!(
        new.starts_with(r##"{"elements":[{"id":"a","type":"rectangle","x":null,"strokeWidth":"grosso","groupIds":null,"boundElements":null,"link":null,"y":6,"version":2,"##),
        "{new}"
    );
    assert!(!new.contains('\n') && !new.contains("fillStyle"), "{new}");
}

#[test]
fn elements_can_enter_and_leave() {
    let new = edit(SITE, |scene| {
        scene.elements.remove(3);
        let raw = json!({"id": "novo", "type": "ellipse", "x": 1.0, "version": 1});
        let Value::Object(raw) = raw else { panic!() };
        scene.elements.push(Element::new(raw));
    });
    let scene = read(&new);
    assert_eq!(scene.elements.len(), 7);
    assert_eq!(scene.elements[6].kind, Kind::Ellipse);
    assert!(new.contains("\"x\": 1,"), "{new}");
    assert!(!new.contains("Fd09sWq7"), "{new}");
    // Os outros continuam com o texto que tinham.
    let kept = &SITE[..SITE.find("\"Fd09sWq7\"").unwrap() - 20];
    assert!(new.starts_with(kept), "{new}");
}

#[test]
fn the_lists_of_the_note_follow_the_scene() {
    for file in [PLAIN, PACKED].iter().flat_map(|file| variants(file)) {
        let new = edit(&file, |scene| {
            element(scene, "Tx81kLpQ").set_source_text("Pronto\nenfim");
            element(scene, "Tx2mNvB4").is_deleted = true;
            element(scene, "Rc3fQm9aTz").link = Some("[[Outra]]".into());
            scene.embedded.insert("ff00".into(), "[[nova.png]]".into());
        });
        assert_same_shape(&file, &new);
        let new = new.replace("\r\n", "\n");
        assert!(
            new.contains("## Text Elements\nPronto\nenfim ^Tx81kLpQ\n\n## Element Links\n"),
            "{new}"
        );
        assert!(!new.contains("^Tx2mNvB4"), "{new}");
        assert!(
            new.contains("## Element Links\nRc3fQm9aTz: [[Outra]]\n\n"),
            "{new}"
        );
        assert!(
            new.contains("a1b2c3d4e5: [[imagem.png]]\n\nff00: [[nova.png]]\n\n%%\n## Drawing"),
            "{new}"
        );
        assert!(new.contains("Anotações minhas, fora das seções."));
        let mut scene = read(&new);
        assert_eq!(
            element(&mut scene, "Tx81kLpQ").source_text(),
            Some("Pronto\nenfim")
        );
    }
}

#[test]
fn only_a_title_written_as_ours_leaves_with_its_last_item() {
    for (title, stays) in [
        ("## Embedded Files\n", false),
        ("# Embedded files\n", true),
        ("## Embedded Files\n\n", true),
    ] {
        let file = PLAIN
            .replace("\r\n", "\n")
            .replace("## Embedded Files\n", title);
        let new = edit(&file, |scene| scene.embedded.clear());
        assert!(!new.contains("[[imagem.png]]"), "{new}");
        assert_eq!(new.contains(title), stays, "{new}");
    }
}

#[test]
fn the_lists_win_over_the_json() {
    let file = PLAIN
        .replace("Revisão 🚀 ^", "Mudado à mão ^")
        .replace("Tx2mNvB4: [[Plano]]", "Tx2mNvB4: [[Outro]]");
    let mut scene = read(&file);
    assert_eq!(
        element(&mut scene, "Tx81kLpQ").source_text(),
        Some("Mudado à mão")
    );
    assert_eq!(
        element(&mut scene, "Tx2mNvB4").link.as_deref(),
        Some("[[Outro]]")
    );
    assert_eq!(scene.write(&file, STAMP).unwrap(), file);
}

#[test]
fn a_link_to_an_address_follows_the_edit() {
    let file = PLAIN.replace("Tx2mNvB4: [[Plano]]", "Tx2mNvB4: https://a.com");
    for link in [Some("https://b.com"), None] {
        let new = edit(&file, |scene| {
            element(scene, "Tx2mNvB4").link = link.map(String::from);
        });
        assert_eq!(element(&mut read(&new), "Tx2mNvB4").link.as_deref(), link);
        assert!(!new.contains("https://a.com"), "{new}");
        assert_eq!(new.contains("Tx2mNvB4: https://b.com"), link.is_some());
    }
}

/// Lê, move o texto, grava e relê: o texto continua inteiro, e uma edição dele
/// não deixa a linha antiga para trás.
fn assert_text_survives(file: &str, id: &str, text: &str) {
    assert_eq!(element(&mut read(file), id).source_text(), Some(text));
    let moved = edit(file, |scene| element(scene, id).x += 1.);
    assert_eq!(element(&mut read(&moved), id).source_text(), Some(text));
    let new = edit(&moved, |scene| element(scene, id).set_source_text("Depois"));
    assert_eq!(element(&mut read(&new), id).source_text(), Some("Depois"));
    assert!(new.contains(&format!("Depois ^{id}\n")), "{new}");
    assert_eq!(new.matches(&format!("^{id}")).count(), 1, "{new}");
}

#[test]
fn carets_and_percents_inside_a_text_are_text() {
    for first in ["E = mc ^2", "%% nota"] {
        let file = PLAIN.replace("Linha um", first);
        let text = format!("{first}\nLinha dois ção");
        assert_text_survives(&file, "Tx2mNvB4", &text);
        assert_eq!(
            element(&mut read(&file), "Tx2mNvB4").link.as_deref(),
            Some("[[Plano]]")
        );
    }
    // O id de um elemento pode ter mais que as 8 letras do plugin.
    let long = "Tx81kLpQ-um-id-comprido";
    assert_text_survives(&PLAIN.replace("Tx81kLpQ", long), long, "Revisão 🚀");
}

#[test]
fn a_line_that_looks_like_the_end_of_another_item_stays_in_the_text() {
    for first in ["ver ^nota-123", "a ^abcdefgh\n\nb ^12345678"] {
        for file in variants(PLAIN) {
            let text = format!("{first}\nfim");
            let new = edit(&file, |scene| {
                element(scene, "Tx2mNvB4").set_source_text(&text);
            });
            let mut scene = read(&new);
            assert_eq!(element(&mut scene, "Tx2mNvB4").source_text(), Some(&*text));
            assert_eq!(scene.write(&new, STAMP).unwrap(), new);
            let after = edit(&new, |scene| {
                element(scene, "Tx2mNvB4").set_source_text("Depois");
            });
            assert!(
                !after.contains("ver ^") && !after.contains("abcdefgh"),
                "{after}"
            );
        }
    }
    // Oito letras que não são de um id, como uma conta.
    let sum = PLAIN.replace("Linha um", "s ^2 = 1440");
    let sum = edit(&sum, |scene| {
        element(scene, "Tx2mNvB4").set_source_text("s ^2 = 1440\nfim");
    });
    let text = element(&mut read(&sum), "Tx2mNvB4")
        .source_text()
        .map(str::to_owned);
    assert_eq!(text.as_deref(), Some("s ^2 = 1440\nfim"));
}

#[test]
fn a_link_with_a_line_break_or_an_odd_id_does_not_break_the_list() {
    let new = edit(PLAIN, |scene| {
        element(scene, "Rc3fQm9aTz").link = Some("[[Nota]]\nff00: [[outra]]".into());
        let mut odd = scene.elements[0].clone();
        odd.id = "a: b\n## Drawing".into();
        scene.elements.push(odd);
    });
    assert!(
        new.contains("\nRc3fQm9aTz: [[Nota]] ff00: [[outra]]\n"),
        "{new}"
    );
    assert_eq!(new.matches("\n## Drawing\n").count(), 1, "{new}");
    assert_eq!(read(&new).elements.len(), read(PLAIN).elements.len() + 1);
}

#[test]
fn what_is_deleted_here_leaves_the_file_with_its_image() {
    let gone = |scene: &mut Scene| {
        for one in &mut scene.elements {
            one.is_deleted |= one.kind == Kind::Image;
        }
    };
    for file in [SITE, PLAIN, PACKED] {
        let mut scene = read(file);
        gone(&mut scene);
        let new = scene.write(file, STAMP).unwrap();
        let back = read(&new);
        assert_eq!(back.elements.len(), scene.elements.len() - 1);
        assert!(back.files.is_empty() && back.embedded.is_empty(), "{new}");
        // Desfeito, volta com a imagem; sem mudança, os mesmos bytes.
        assert_eq!(scene.write(&new, STAMP).unwrap(), new);
        let undone = read(&read(file).write(&new, STAMP).unwrap());
        let whole = read(file);
        assert_eq!(
            (undone.files, undone.embedded),
            (whole.files, whole.embedded)
        );
        assert_eq!(undone.elements.len(), whole.elements.len());
    }
    // O que já vinha apagado no arquivo fica.
    let old = SITE.replacen("\"isDeleted\": false", "\"isDeleted\": true", 1);
    let new = edit(&old, |scene| scene.elements[1].x += 1.);
    assert_eq!(read(&new).elements.len(), read(&old).elements.len());
}

#[test]
fn what_would_not_open_again_is_not_written() {
    let refused = |scene: &Scene| scene.write(SITE, STAMP).unwrap_err().problem;
    let mut scene = read(SITE);
    let one = Element::new(json!({"type": "ellipse"}).as_object().cloned().unwrap());
    scene.elements.resize(MAX_ELEMENTS + 1, one);
    assert_eq!(refused(&scene), Problem::TooManyElements);
    scene.elements.truncate(MAX_ELEMENTS);
    assert_eq!(
        read(&scene.write(SITE, STAMP).unwrap()).elements.len(),
        MAX_ELEMENTS
    );

    let mut scene = read(SITE);
    let points = vec![json!([0, 0]); MAX_POINTS + 1];
    scene.elements[0].raw.insert("points".into(), points.into());
    assert_eq!(refused(&scene), Problem::TooManyPoints);

    let mut scene = read(SITE);
    scene.files.insert("f".into(), "a".repeat(MAX_BYTES).into());
    assert_eq!(refused(&scene), Problem::TooLarge);
    let commas = ",".repeat(MAX_COMMAS + 1);
    scene.files.insert("f".into(), commas.into());
    assert_eq!(refused(&scene), Problem::TooLarge);
}

#[test]
fn what_the_plugin_puts_around_a_text_stays_out_of_it() {
    let dummy = PLAIN.replace("## Text Elements\n", "## Text Elements\n^_dummy!_\n\n");
    assert_text_survives(&dummy, "Tx81kLpQ", "Revisão 🚀");
    let prefix = "%%***>>>text element-link:[[Plano]]<<<***%%";
    let old = PLAIN.replace("\nLinha um\n", &format!("\n{prefix}Linha um\n"));
    let text = "Linha um\nLinha dois ção";
    assert_eq!(
        element(&mut read(&old), "Tx2mNvB4").source_text(),
        Some(text)
    );
    let new = edit(&old, |scene| {
        element(scene, "Tx2mNvB4").set_source_text("Depois");
    });
    assert!(
        new.contains(&format!("{prefix}Depois ^Tx2mNvB4\n")),
        "{new}"
    );
}

#[test]
fn old_and_long_items_of_the_images_are_whole() {
    let formula = "$$\\sum x\ny: 2$$";
    let file = PLAIN
        .replace("## Embedded Files", "## Embedded files")
        .replace("a1b2c3d4e5: ", &format!("eq01: {formula}\n\na1b2c3d4e5: "));
    let scene = read(&file);
    assert_eq!(scene.embedded["eq01"], formula);
    assert_eq!(scene.embedded["a1b2c3d4e5"], "[[imagem.png]]");
    let new = edit(&file, |scene| {
        scene.embedded.remove("eq01");
        scene.embedded.insert("ff00".into(), "[[nova.png]]".into());
    });
    assert!(!new.contains("sum") && !new.contains("y: 2"), "{new}");
    assert_eq!(new.matches("## Embedded").count(), 1, "{new}");
    assert_eq!(read(&new).embedded.len(), 2);
}

/// Um bloco feito para estourar: cada código pede a entrada que ainda está
/// sendo criada, uma letra maior que a anterior.
fn growing(codes: usize, close: bool) -> String {
    let mut bits = Vec::new();
    let mut put = |number: usize, width: u32| {
        bits.extend((0..width).map(|at| number >> at & 1));
    };
    let width = |code: usize| usize::BITS - code.leading_zeros();
    put(0, 2);
    put(usize::from(b'a'), 8);
    for code in 4..4 + codes {
        put(code, width(code));
    }
    if close {
        // Uma letra a mais, porque o `lz-str` a busca antes de usar o último bit.
        put(2, width(4 + codes));
        put(0, 6);
    }
    const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    bits.chunks(6)
        .map(|six| (0..6).fold(0, |number, at| number << 1 | six.get(at).unwrap_or(&0)))
        .map(|number| char::from(LETTERS[number]))
        .collect()
}

#[test]
fn a_block_that_grows_too_much_is_not_unpacked() {
    let small = growing(300, true);
    let length = lz_str::decompress_from_base64(&small).unwrap().len();
    assert_eq!(length, 301 * 302 / 2);
    let real = [PACKED, REAL_PACKED].map(|file| {
        let block = Block::find(file).unwrap();
        file[block.body].split_whitespace().collect::<String>()
    });
    for packed in real.iter().chain([&small]) {
        let length = lz_str::decompress_from_base64(packed).unwrap().len();
        assert!(packed::exceeds(packed, length - 1));
        assert!(!packed::exceeds(packed, length));
    }
    let bomb = growing(20_000, false);
    let note = format!("## Drawing\n```compressed-json\n{bomb}\n```\n");
    assert_eq!(Scene::read(&note).unwrap_err().problem, Problem::TooLarge);
}

#[test]
fn blank_lines_at_the_ends_of_a_text_are_kept() {
    // No JSON a linha vazia é `\n` escapado; na lista, uma linha de verdade.
    let file = PLAIN
        .replace("\"Revisão 🚀\"", "\"\\nRevisão 🚀\"")
        .replace("\nRevisão 🚀 ^", "\n\nRevisão 🚀 ^");
    let mut scene = read(&file);
    assert_eq!(
        element(&mut scene, "Tx81kLpQ").source_text(),
        Some("\nRevisão 🚀")
    );
}

#[test]
fn a_missing_section_is_created() {
    let start = PLAIN.find("## Text Elements").unwrap();
    let end = PLAIN.find("%%\n## Drawing").unwrap();
    let file = format!("{}{}", &PLAIN[..start], &PLAIN[end..]);
    let new = edit(&file, |scene| {
        element(scene, "Tx81kLpQ").set_source_text("Novo");
        element(scene, "Rc3fQm9aTz").link = Some("[[Nota]]".into());
    });
    let expected = "## Text Elements\nNovo ^Tx81kLpQ\n\n## Element Links\nRc3fQm9aTz: [[Nota]]\n\n%%\n## Drawing";
    assert!(new.contains(expected), "{new}");
}

#[test]
fn a_repeated_block_id_and_old_headings_are_accepted() {
    let file = PLAIN
        .replace("## ", "# ")
        .replace("Linha um\n", "Antes ^Tx2mNvB4\n\nLinha um\n");
    let mut scene = read(&file);
    // Vale o último, como no plugin.
    assert_eq!(
        element(&mut scene, "Tx2mNvB4").source_text(),
        Some("Linha um\nLinha dois ção")
    );
    element(&mut scene, "Tx2mNvB4").set_source_text("Depois");
    let new = scene.write(&file, STAMP).unwrap();
    assert!(
        new.contains("Antes ^Tx2mNvB4\n\nDepois ^Tx2mNvB4\n\n# Element Links"),
        "{new}"
    );
}

#[test]
fn limits_and_broken_files_say_the_line() {
    let problem = |file: &str| {
        let Error { line, problem } = Scene::read(file).unwrap_err();
        (line, problem)
    };
    assert_eq!(problem("{\n\"elements\": [\n,]}"), (3, Problem::NotJson));
    assert_eq!(problem("{\"type\": \"x\"}"), (1, Problem::NotADrawing));
    assert_eq!(
        problem("{\"elements\": [\n{},\nnull]}"),
        (3, Problem::NotADrawing)
    );
    assert_eq!(problem("uma nota\ncomum"), (2, Problem::NoDrawingBlock));
    let note = "## Drawing\n```json\n{\n\"elements\": nada}\n```\n";
    assert_eq!(problem(note), (4, Problem::NotJson));
    // `u` é um código que o `lz-string` não tem. Lixo que ele aceita cai no JSON.
    let packed = "## Drawing\n```compressed-json\nwAAA\n```\n";
    assert_eq!(problem(packed), (2, Problem::BadCompression));
    let huge = " ".repeat(MAX_BYTES + 1);
    assert_eq!(problem(&huge), (1, Problem::TooLarge));
    let many = format!("{{\"elements\":[{}{{}}]}}", "{},".repeat(MAX_ELEMENTS));
    assert_eq!(problem(&many), (1, Problem::TooManyElements));
    let values = format!("{{\"elements\":[], \"x\": [{}0]}}", "0,".repeat(MAX_COMMAS));
    assert_eq!(problem(&values), (1, Problem::TooLarge));
    let points = "0,".repeat(MAX_POINTS);
    let long = format!("{{\"elements\":[\n{{\"points\":[{points}0]}}]}}");
    assert_eq!(problem(&long), (2, Problem::TooManyPoints));
    let deep = format!("{{\"elements\":[{}", "[".repeat(100_000));
    assert_eq!(problem(&deep), (1, Problem::NotJson));
    assert_eq!(
        read(SITE).write("{", STAMP).unwrap_err().problem,
        Problem::NotJson
    );
}

#[test]
fn random_input_does_not_bring_the_program_down() {
    const PIECES: [&str; 12] = [
        "{",
        "}",
        "[",
        "]",
        "\"",
        ",",
        "\n",
        "```",
        "## Drawing",
        " ^a",
        "%%",
        "🚀",
    ];
    let mut seed = 0x2545_f491_4f6c_dd1du64;
    let mut next = |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % limit.max(1) as u64) as usize
    };
    for round in 0..3_000 {
        let mut chars: Vec<char> = ALL[round % 3].chars().collect();
        for _ in 0..=next(4) {
            let at = next(chars.len());
            let end = (at + next(40)).min(chars.len());
            match next(3) {
                0 => chars.drain(at..end).for_each(drop),
                1 => drop(chars.splice(at..at, PIECES[next(PIECES.len())].chars())),
                _ => chars.truncate(at.max(chars.len() / 2)),
            }
        }
        let file: String = chars.into_iter().collect();
        if let Ok(mut scene) = Scene::read(&file) {
            assert_eq!(scene.write(&file, STAMP).unwrap(), file);
            for one in &mut scene.elements {
                one.x += 1.;
                one.set_source_text("x");
            }
            scene.write(&file, STAMP).unwrap();
        }
    }
}
