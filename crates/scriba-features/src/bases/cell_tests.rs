use super::*;
use scriba_core::frontmatter::PropertyType as T;

#[test]
fn list_keeps_the_existing_style() {
    let block = "---\ntags:\n  - a\n---\nbody\n";
    assert_eq!(
        write_cell(block, "tags", T::List, "x, y").unwrap(),
        "---\ntags:\n  - x\n  - y\n---\nbody\n"
    );
    let inline = "---\ntags: [a]\n---\n";
    assert_eq!(
        write_cell(inline, "tags", T::List, "x, y").unwrap(),
        "---\ntags: [x, y]\n---\n"
    );
}

#[test]
fn scalar_types_are_canonical() {
    let note = "---\ntitle: t\n---\n";
    let date = write_cell(note, "due", T::Date, " 2026-03-04 ").unwrap();
    assert!(date.contains("due: 2026-03-04\n"));
    assert!(write_cell(note, "due", T::Date, "soon").is_none());
    let done = write_cell(note, "done", T::Checkbox, "false").unwrap();
    assert!(done.contains("done: false\n"));
    assert!(write_cell(note, "done", T::Checkbox, "maybe").is_none());
    let n = write_cell(note, "n", T::Number, "3.5").unwrap();
    assert!(n.contains("n: 3.5\n"));
    assert!(write_cell(note, "n", T::Number, "x").is_none());
}

#[test]
fn new_key_without_frontmatter_creates_the_block() {
    assert_eq!(
        write_cell("body\n", "n", T::Number, "2").unwrap(),
        "---\nn: 2\n---\nbody\n"
    );
}

#[test]
fn only_the_key_lines_change() {
    let note = "\u{feff}---\r\n# c\r\nzeta: 1\r\ntitle: old # k\r\nother: [a,b]\r\n---\r\nbody";
    let out = write_cell(note, "title", T::Text, "new").unwrap();
    assert_eq!(out, note.replace("title: old", "title: new"));
}

#[test]
fn file_and_formula_are_refused() {
    assert!(write_cell("x", "file.name", T::Text, "a").is_none());
    assert!(write_cell("x", "formula.f", T::Text, "a").is_none());
}
