//! Desfazer, refazer, copiar e colar.

use serde_json::{Value, json};

use super::*;
use crate::edit::{Command, Layering, Source};

const SITE_SMALL: &str = include_str!("../../../tests/files/site.excalidraw");
const PLAIN: &str = include_str!("../../../tests/files/plain.excalidraw.md");
const SITE: &str = include_str!("../../../tests/files/real-site.excalidraw");

fn undo(editor: &mut Editor) -> Changes {
    editor.run(Command::Undo)
}

fn redo(editor: &mut Editor) -> Changes {
    editor.run(Command::Redo)
}

/// O arquivo depois de escrito, como o quadro faz a cada gesto.
fn write(editor: &Editor, text: &mut String, step: u64) {
    let stamp = Stamp {
        updated: step,
        nonce: step as u32,
    };
    *text = editor.scene().write(text, stamp).unwrap();
}

/// Sem os números dos campos que sobem a cada mudança.
fn unversioned(text: &str) -> String {
    let mut out = text.to_owned();
    for key in ["\"version\"", "\"versionNonce\"", "\"updated\""] {
        let mut parts = out.split(key);
        let mut new = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            let rest = part.trim_start_matches([':', ' ']);
            let rest = rest.trim_start_matches(|c: char| c.is_ascii_digit());
            new.push_str(key);
            new.push_str(rest);
        }
        out = new;
    }
    out
}

fn ids(editor: &Editor) -> Vec<String> {
    let elements = editor.scene().elements.iter();
    elements.map(|one| one.id.clone()).collect()
}

#[test]
fn a_hundred_steps_back_and_forth_return_the_same_bytes() {
    for start in [SITE_SMALL, PLAIN] {
        back_and_forth(start);
    }
}

fn back_and_forth(start: &str) {
    let mut editor = Editor::new(Scene::read(start).unwrap());
    let mut file = start.to_owned();
    editor.paste("um texto", [900., 900.]);
    write(&editor, &mut file, 0);
    // Daqui em diante os passos mexem no que já estava no arquivo.
    click(&mut editor, [120., 100.], NONE);
    assert_eq!(editor.selected().next().unwrap().id, "Rc3fQm9aTz");
    for step in 1..100 {
        match step % 10 {
            3 => editor.run(Command::Duplicate),
            6 => editor.run(Command::Layer(Layering::Back)),
            8 => editor.run(Command::Layer(Layering::Front)),
            _ => editor.pointer(Event::Nudge { by: [1., 0.] }, NONE),
        };
        write(&editor, &mut file, step);
    }
    let end = file.clone();
    for step in 0..100 {
        assert!(undo(&mut editor).done, "{step}");
        write(&editor, &mut file, 100 + step);
    }
    assert!(!undo(&mut editor).done);
    assert_eq!(unversioned(&file), unversioned(start));
    // Desfazer sobe a versão, como no Excalidraw.
    assert_ne!(file, start);
    for step in 0..100 {
        assert!(redo(&mut editor).done, "{step}");
        write(&editor, &mut file, 200 + step);
    }
    assert_eq!(unversioned(&file), unversioned(&end));
}

#[test]
fn a_gesture_is_one_step_and_a_new_one_drops_what_was_undone() {
    let mut editor = editor(json!([rect("a", [0., 0., 100., 50.], json!({}))]));
    drag(&mut editor, [50., 25.], [90., 65.], NONE);
    assert_eq!(editor.scene().elements[0].x, 40.);
    let back = undo(&mut editor);
    assert_eq!((back.elements, back.done), (vec![0], true));
    assert_eq!(editor.scene().elements[0].x, 0.);
    assert_eq!(editor.selected().count(), 1);
    editor.pointer(Event::Nudge { by: [0., 1.] }, NONE);
    assert!(!redo(&mut editor).done);
}

#[test]
fn reading_the_same_text_again_keeps_the_steps_and_a_change_outside_drops_them() {
    let start = text(json!([rect("a", [0., 0., 100., 50.], json!({}))]));
    for same_text in [true, false] {
        let mut old = Editor::new(Scene::read(&start).unwrap());
        click(&mut old, [50., 25.], NONE);
        old.pointer(Event::Nudge { by: [1., 0.] }, NONE);
        let mut file = start.clone();
        write(&old, &mut file, 1);
        let mut new = Editor::new(Scene::read(&file).unwrap());
        new.keep(&old, same_text);
        assert_eq!(undo(&mut new).done, same_text);
        assert_eq!(new.scene().elements[0].x, if same_text { 0. } else { 1. });
    }
}

/// A área de transferência do site: os elementos como ele os grava.
fn copied_from_the_site() -> String {
    let site: Value = serde_json::from_str(SITE).unwrap();
    json!({
        "type": "excalidraw/clipboard",
        "elements": site["elements"],
        "files": {},
    })
    .to_string()
}

#[test]
fn what_the_site_copied_is_pasted_around_the_pointer_with_new_ids() {
    let mut editor = editor(json!([]));
    let copied = copied_from_the_site();
    let original = Scene::read(SITE).unwrap().elements;
    let (changes, files) = editor.paste(&copied, [1000., 500.]);
    assert!(changes.done && files.is_empty());
    let pasted = &editor.scene().elements;
    assert_eq!(pasted.len(), original.len());
    assert!(
        pasted
            .iter()
            .zip(&original)
            .all(|(new, old)| new.id != old.id && new.kind == old.kind)
    );
    let middle = Quad::around(pasted.iter()).unwrap().center;
    assert!((middle[0] - 1000.).abs() < 1e-6 && (middle[1] - 500.).abs() < 1e-6);
    // Colar de novo na mesma cena não repete ids, e um passo tira cada colagem.
    editor.paste(&copied, [0., 0.]);
    let mut all = ids(&editor);
    all.sort();
    all.dedup();
    assert_eq!(all.len(), 2 * original.len());
    undo(&mut editor);
    undo(&mut editor);
    assert!(editor.scene().elements.is_empty());
}

#[test]
fn what_was_copied_goes_with_its_images_and_comes_back() {
    let mut first = editor(json!([
        rect("a", [0., 0., 100., 50.], json!({ "groupIds": ["g"] })),
        { "id": "i", "type": "image", "x": 200, "y": 0, "width": 10, "height": 10,
          "fileId": "f", "groupIds": ["g"], "frameId": "gone" },
    ]));
    click(&mut first, [50., 25.], NONE);
    let entry = json!({ "id": "f", "dataURL": "data:image/png;base64,AAAA" });
    let copied = first.copy(|id| (id == "f").then(|| entry.clone())).unwrap();
    let mut second = editor(json!([]));
    let (_, files) = second.paste(&copied, [0., 0.]);
    assert_eq!(files, [("f".to_owned(), entry.clone())]);
    let [a, i] = &second.scene().elements[..] else {
        panic!("dois elementos");
    };
    assert_eq!(a.group_ids, i.group_ids);
    assert_ne!(a.group_ids, ["g"]);
    assert_eq!(i.raw["frameId"], Value::Null);
    assert_eq!(second.selected().count(), 2);
    second.link_file("f", Source::Inline(entry));
    // A imagem que a cena já tem não é guardada de novo.
    assert!(second.paste(&copied, [0., 0.]).1.is_empty());
}

#[test]
fn undoing_an_image_takes_its_file_out_and_redo_puts_it_back() {
    let inline = json!({ "dataURL": "data:image/png;base64,AAAA" });
    let listed = "## Embedded Files\na1b2c3d4e5: [[imagem.png]]\n\n";
    let bare = PLAIN.replace("\r\n", "\n").replace(listed, "");
    assert!(!bare.contains("Embedded Files"));
    for (start, source, written) in [
        (SITE_SMALL, Source::Inline(inline), "base64,AAAA"),
        (PLAIN, Source::Vault("x.png".into()), "[[x.png]]"),
        (&bare, Source::Vault("x.png".into()), "[[x.png]]"),
    ] {
        let mut editor = Editor::new(Scene::read(start).unwrap());
        let mut file = start.to_owned();
        let (id, _) = editor.insert_image([0., 0.], [10., 10.], 100.);
        editor.link_file(&id, source);
        write(&editor, &mut file, 1);
        assert!(file.contains(written));
        let end = file.clone();
        undo(&mut editor);
        write(&editor, &mut file, 2);
        assert!(!file.contains(written));
        assert_eq!(unversioned(&file), unversioned(start));
        redo(&mut editor);
        write(&editor, &mut file, 3);
        assert_eq!(unversioned(&file), unversioned(&end));
    }
}

#[test]
fn a_child_copied_without_its_frame_is_pasted_out_of_it() {
    let mut editor = editor(json!([
        { "id": "m", "type": "frame", "x": 0, "y": 0, "width": 100, "height": 100 },
        rect("a", [10., 10., 20., 20.], json!({ "frameId": "m" })),
    ]));
    click(&mut editor, [20., 20.], NONE);
    let copied = editor.copy(|_| None).unwrap();
    editor.paste(&copied, [500., 500.]);
    assert_eq!(editor.scene().elements[2].raw["frameId"], Value::Null);
    assert_eq!(editor.scene().elements[1].raw["frameId"], json!("m"));
}

#[test]
fn loose_text_becomes_a_text_element_and_an_image_a_new_one() {
    let mut editor = editor(json!([]));
    let (changes, _) = editor.paste("um\r\ndois", [10., 10.]);
    assert!(changes.done);
    let text = &editor.scene().elements[0];
    assert_eq!(text.source_text(), Some("um\ndois"));
    let (file, changes) = editor.insert_image([100., 100.], [800., 400.], 200.);
    assert!(changes.done && file.len() == 40);
    let image = &editor.scene().elements[1];
    assert_eq!((image.width, image.height), (200., 100.));
    assert_eq!((image.x, image.y), (0., 50.));
    assert_eq!(image.raw["fileId"], json!(file));
    undo(&mut editor);
    assert_eq!(ids(&editor).len(), 1);
    redo(&mut editor);
    assert_eq!(editor.scene().elements[1].raw["fileId"], json!(file));
}
