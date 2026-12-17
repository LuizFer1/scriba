use super::*;

fn shown(source: &str, revealed: bool) -> String {
    units(source)
        .iter()
        .map(|unit| DisplayText::for_unit(source, unit, revealed).text)
        .collect()
}

fn read(source: &str) -> String {
    units(source)
        .iter()
        .map(|unit| DisplayText::for_unit_reading(source, unit).text)
        .collect()
}

#[test]
fn a_paragraph_id_hides_unless_revealed() {
    let source = "Decidimos lançar a v0.7 em março. ^decisao";
    assert_eq!(shown(source, false), "Decidimos lançar a v0.7 em março.");
    assert_eq!(read(source), "Decidimos lançar a v0.7 em março.");
    assert_eq!(shown(source, true), source);
}

#[test]
fn a_list_item_id_hides() {
    let source = "- item ^abc\n- outro\n";
    assert!(!shown(source, false).contains("^abc"));
    assert!(!read(source).contains("^abc"));
}

#[test]
fn an_id_alone_after_a_table_hides() {
    let source = "| a | b |\n|---|---|\n| 1 | 2 |\n\n^tabela\n";
    assert!(!shown(source, false).contains("^tabela"));
    assert!(!read(source).contains("^tabela"));
    assert!(shown(source, true).contains("^tabela"));
}

#[test]
fn a_caret_inside_text_or_code_shows() {
    assert_eq!(shown("a^b", false), "a^b");
    assert_eq!(shown("x ^a y", false), "x ^a y");
    assert_eq!(shown("`x ^id`", false), "x ^id");
    assert_eq!(shown("```\ncode ^id\n```", false), "code ^id");
}
