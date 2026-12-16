use super::*;

fn scalar(v: &str) -> Value {
    Value::Scalar(v.into())
}

fn list(v: &[&str]) -> Value {
    Value::List(v.iter().map(|s| (*s).to_owned()).collect())
}

fn ten_keys(eol: &str) -> String {
    let mut text = format!("---{eol}# topo{eol}");
    for n in 0..10 {
        text.push_str(&format!("k{n}: v{n} # c{n}{eol}"));
    }
    text.push_str(&format!("---{eol}corpo{eol}"));
    text
}

#[test]
fn writes_each_type_and_reads_it_back() {
    let cases = [
        (PropertyType::Text, "olá: mundo"),
        (PropertyType::Number, "12.5"),
        (PropertyType::Checkbox, "true"),
        (PropertyType::Date, "2026-12-15"),
        (PropertyType::Datetime, "2026-12-15T09:30"),
    ];
    for (ty, raw) in cases {
        let text = format(ty, raw).expect("formatável");
        let out = set("---\na: 1\n---\n", "x", Some(&scalar(&text)));
        assert_eq!(get(&out, "x"), Some(scalar(&text)), "{ty:?}");
    }
    let out = set("---\na: 1\n---\n", "x", Some(&list(&["um", "dois, três"])));
    assert_eq!(get(&out, "x"), Some(list(&["um", "dois, três"])));
}

#[test]
fn changing_one_key_leaves_other_bytes_alone() {
    for eol in ["\n", "\r\n"] {
        let text = ten_keys(eol);
        let out = set(&text, "k5", Some(&scalar("novo")));
        let want = text.replace(&format!("k5: v5 # c5{eol}"), &format!("k5: novo # c5{eol}"));
        assert_eq!(out, want);
    }
}

#[test]
fn keeps_inline_and_block_list_style() {
    let inline = "---\r\ntags: [a, b]\r\n---\r\n";
    assert_eq!(
        set(inline, "tags", Some(&list(&["c", "d"]))),
        "---\r\ntags: [c, d]\r\n---\r\n"
    );
    let block = "---\ntags:\n    - a\n    - b\n---\n";
    assert_eq!(
        set(block, "tags", Some(&list(&["c"]))),
        "---\ntags:\n    - c\n---\n"
    );
}

#[test]
fn unsupported_value_is_untouched() {
    let text = "---\nmeta:\n  a: 1\n---\n";
    assert_eq!(set(text, "meta", Some(&Value::Unsupported)), text);
    assert_eq!(create_block("corpo\n", "m", &Value::Unsupported), "corpo\n");
    assert_eq!(
        rename(text, "meta", "info").as_deref(),
        Some("---\ninfo:\n  a: 1\n---\n")
    );
}

#[test]
fn creates_block_keeping_bom_and_eol() {
    let out = create_block("\u{feff}corpo\r\n", "a", &scalar("1"));
    assert_eq!(out, "\u{feff}---\r\na: 1\r\n---\r\ncorpo\r\n");
}

#[test]
fn renames_in_place_keeping_value_and_comment() {
    let text = ten_keys("\r\n");
    let out = rename(&text, "k3", "novo nome").expect("renomeia");
    assert_eq!(out, text.replace("k3: v3", "novo nome: v3"));
    assert_eq!(get(&out, "novo nome"), Some(scalar("v3")));
}

#[test]
fn rename_refuses_existing_missing_or_empty() {
    let text = ten_keys("\n");
    assert_eq!(rename(&text, "k1", "k2"), None);
    assert_eq!(rename(&text, "zzz", "w"), None);
    assert_eq!(rename(&text, "k1", ""), None);
    assert_eq!(rename(&text, "k1", "k1").as_deref(), Some(text.as_str()));
}

#[test]
fn renames_quoted_key_and_quotes_when_needed() {
    let text = "---\n\"a b\": 1\nc: 2\n---\n";
    let out = rename(text, "a b", "x").expect("renomeia");
    assert_eq!(out, "---\n\"x\": 1\nc: 2\n---\n");
    let out = rename(text, "c", "d: e").expect("renomeia");
    assert_eq!(get(&out, "d: e"), Some(scalar("2")));
    assert!(out.contains("\"d: e\": 2"));
}

#[test]
fn removing_last_key_leaves_valid_empty_block() {
    let out = remove("---\na: 1\n---\ncorpo\n", "a");
    assert_eq!(out, "---\n---\ncorpo\n");
    assert_eq!(properties(&out), Some(Vec::new()));
    assert_eq!(body(&out), "corpo\n");
    assert_eq!(remove(&out, "a"), out);
}
