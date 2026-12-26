use super::*;

#[gpui_kit::test]
fn ctrl_shift_v_pastes_the_url_raw_over_a_selection(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "veja isto aqui\n")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    click_text(&shell, cx, "isto", Modifiers::none());
    let at = editor.read_with(cx, |editor, _| editor.text().find("isto").unwrap());
    editor.update(cx, |editor, cx| editor.select(at..at + 4, cx));
    cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(
        "https://x.y".to_owned(),
    ));
    keys(cx, "ctrl-shift-v");
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_owned()),
        "veja https://x.y aqui\n"
    );
}

use gpui_kit::{ClipboardItem, Image, ImageFormat};
use scriba_core::links::LinkStyle;
use scriba_core::vault::AttachmentLocation;
use scriba_shell::workspace::note_view::Dropped;
use std::path::Path;

fn encoded(format: image::ImageFormat) -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    let pixel = image::DynamicImage::ImageRgb8(image::RgbImage::new(1, 1));
    pixel.write_to(&mut bytes, format).unwrap();
    bytes.into_inner()
}

/// Abre `p/a.md`, configura os anexos e cola a imagem `times` vezes.
fn paste_images(
    cx: &mut TestAppContext,
    config: impl FnOnce(&mut scriba_shell::workspace::store::VaultConfig),
    clip: Image,
    times: usize,
) -> (TempDir, String) {
    let dir = vault(&[("p/a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "p/a.md");
    let store = cx.update(|_, cx| shell.read(cx).store().clone());
    cx.update(|_, cx| store.update(cx, |store, cx| store.update_config(config, cx)));
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    for _ in 0..times {
        cx.write_to_clipboard(ClipboardItem::new_image(&clip));
        keys(cx, "ctrl-v");
        settle(cx);
    }
    let text = editor.read_with(cx, |editor, _| editor.text().to_owned());
    (dir, text)
}

fn pngs(dir: &TempDir, folder: &str) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir.path().join(folder))
        .unwrap()
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".png"))
        .collect();
    names.sort();
    names
}

fn png() -> Image {
    Image::from_bytes(ImageFormat::Png, encoded(image::ImageFormat::Png))
}

#[gpui_kit::test]
fn a_pasted_image_is_saved_where_the_attachments_go(cx: &mut TestAppContext) {
    let cases = [
        (AttachmentLocation::VaultRoot, "", ""),
        (AttachmentLocation::Folder, "Anexos", "Anexos"),
        (AttachmentLocation::NoteFolder, "", "p"),
        (AttachmentLocation::NoteSubfolder, "img", "p/img"),
    ];
    for (location, folder, saved_in) in cases {
        let (dir, text) = paste_images(
            cx,
            |config| {
                config.attachment_location = location;
                config.attachment_folder = folder.to_owned();
            },
            png(),
            1,
        );
        let names = pngs(&dir, saved_in);
        assert_eq!(names.len(), 1, "{location:?}");
        assert!(
            names[0].starts_with(&format!("{} ", scriba_shell::i18n::t("paste.image_prefix"))),
            "{names:?}"
        );
        assert_eq!(text, format!("![[{}]]", names[0]), "{location:?}");
    }
}

#[gpui_kit::test]
fn a_pasted_image_follows_the_markdown_style(cx: &mut TestAppContext) {
    let (dir, text) = paste_images(
        cx,
        |config| config.link_style = LinkStyle::Markdown,
        png(),
        1,
    );
    let names = pngs(&dir, "");
    assert_eq!(text, format!("![]({})", names[0].replace(' ', "%20")));
}

#[gpui_kit::test]
fn pasting_twice_in_the_same_second_numbers_the_second(cx: &mut TestAppContext) {
    let (dir, text) = paste_images(cx, |_| {}, png(), 2);
    let names = pngs(&dir, "");
    assert_eq!(names.len(), 2, "{names:?}");
    let stamp = |name: &str| name.chars().take_while(|c| c != &'.').collect::<String>();
    // Se o relógio virou o segundo no meio, os nomes já diferem.
    assert!(
        names[1] == format!("{} 2.png", stamp(&names[0])) || stamp(&names[0]) != stamp(&names[1])
    );
    assert_eq!(text.matches("![[").count(), 2, "{text}");
}

#[gpui_kit::test]
fn a_pasted_bmp_is_saved_as_a_readable_png(cx: &mut TestAppContext) {
    let bmp = Image::from_bytes(ImageFormat::Bmp, encoded(image::ImageFormat::Bmp));
    let (dir, _) = paste_images(cx, |_| {}, bmp, 1);
    let names = pngs(&dir, "");
    assert_eq!(names.len(), 1);
    let saved = std::fs::read(dir.path().join(&names[0])).unwrap();
    assert!(image::load_from_memory_with_format(&saved, image::ImageFormat::Png).is_ok());
}

#[gpui_kit::test]
fn a_pasted_image_can_be_undone_and_the_file_stays(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    cx.write_to_clipboard(ClipboardItem::new_image(&png()));
    keys(cx, "ctrl-v");
    settle(cx);
    keys(cx, "ctrl-z");
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_owned()),
        ""
    );
    assert_eq!(pngs(&dir, "").len(), 1);
}

#[gpui_kit::test]
fn a_pasted_image_in_reading_mode_creates_no_file(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x")]);
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.update(cx, |editor, cx| {
        editor.set_mode(scriba_shell::editor::EditorMode::Reading, cx)
    });
    cx.write_to_clipboard(ClipboardItem::new_image(&png()));
    keys(cx, "ctrl-v");
    settle(cx);
    assert!(pngs(&dir, "").is_empty());
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_owned()),
        "x"
    );
}

/// Solta `item` na nota `a.md` em `at`. O drop do GPUI não é simulável aqui:
/// o teste chama `drop_on_note`, o que o evento `Dropped` faria.
fn drop_item(
    cx: &mut TestAppContext,
    files: &[(&str, &str)],
    item: impl FnOnce(&Path) -> Dropped,
    at: usize,
) -> (TempDir, String, usize) {
    let dir = vault(files);
    let outside = TempDir::new().unwrap();
    let item = item(outside.path());
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let id = cx.update(|_, cx| shell.read(cx).active_tab_id().unwrap());
    shell.update_in(cx, |shell, window, cx| {
        shell.drop_on_note(id, at, &item, window, cx)
    });
    settle(cx);
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    let warnings = cx.update(|window, cx| window.notifications(cx).len());
    (
        dir,
        editor.read_with(cx, |editor, _| editor.text().to_owned()),
        warnings,
    )
}

fn entry(path: &str, is_dir: bool) -> impl FnOnce(&Path) -> Dropped + '_ {
    move |_| Dropped::Entry {
        path: scriba_core::vault::VaultPath::new(path).unwrap(),
        is_dir,
    }
}

fn external(name: &'static str) -> impl FnOnce(&Path) -> Dropped {
    move |outside| {
        let file = outside.join(name);
        std::fs::write(&file, encoded(image::ImageFormat::Png)).unwrap();
        Dropped::External(vec![file])
    }
}

#[gpui_kit::test]
fn dropping_a_note_from_the_tree_inserts_its_link(cx: &mut TestAppContext) {
    let files = [("a.md", "texto"), ("Ideias.md", "")];
    let (_dir, text, _) = drop_item(cx, &files, entry("Ideias.md", false), 0);
    assert_eq!(text, "[[Ideias]]texto");
}

#[gpui_kit::test]
fn dropping_a_folder_does_nothing(cx: &mut TestAppContext) {
    let files = [("a.md", "texto"), ("Pasta/b.md", "")];
    let (_dir, text, _) = drop_item(cx, &files, entry("Pasta", true), 0);
    assert_eq!(text, "texto");
}

#[gpui_kit::test]
fn dropping_an_external_png_copies_it_to_the_attachments(cx: &mut TestAppContext) {
    let (dir, text, _) = drop_item(cx, &[("a.md", "")], external("img.png"), 0);
    assert_eq!(text, "![[img.png]]");
    assert!(dir.path().join("img.png").is_file());
}

#[gpui_kit::test]
fn dropping_an_external_text_file_only_warns(cx: &mut TestAppContext) {
    let (dir, text, warnings) = drop_item(cx, &[("a.md", "texto")], external("nota.txt"), 0);
    assert_eq!(warnings, 1);
    assert_eq!(text, "texto");
    assert!(!dir.path().join("nota.txt").exists());
}

#[gpui_kit::test]
fn dropping_an_image_in_reading_mode_creates_no_file(cx: &mut TestAppContext) {
    let dir = vault(&[("a.md", "x")]);
    let outside = TempDir::new().unwrap();
    let item = external("img.png")(outside.path());
    let (shell, cx) = open(cx, Settings::default(), dir.path());
    open_note(&shell, cx, "a.md");
    let id = cx.update(|_, cx| shell.read(cx).active_tab_id().unwrap());
    let editor = cx.update(|_, cx| shell.read(cx).active_editor(cx).unwrap());
    editor.update(cx, |editor, cx| {
        editor.set_mode(scriba_shell::editor::EditorMode::Reading, cx)
    });
    shell.update_in(cx, |shell, window, cx| {
        shell.drop_on_note(id, 0, &item, window, cx)
    });
    settle(cx);
    assert!(pngs(&dir, "").is_empty());
    assert_eq!(
        editor.read_with(cx, |editor, _| editor.text().to_owned()),
        "x"
    );
}
