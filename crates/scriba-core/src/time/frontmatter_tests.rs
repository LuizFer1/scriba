use super::*;

fn scalar(v: &str) -> Value {
    Value::Scalar(v.into())
}

fn list(v: &[&str]) -> Value {
    Value::List(v.iter().map(|s| (*s).to_owned()).collect())
}

const NOTE: &str = "\u{feff}---\r\n# comentário\r\ntitle: Reunião: ção\r\nstart: 2026-12-09T10:00 # manhã\r\nmeta:\r\n  a: 1\r\n\r\n  b: |\r\n    texto\r\ntags:\r\n- um\r\n# meio\r\n- \"dois, três\"\r\nempty:\r\n---\r\ncorpo\r\nstart: não mexer\r\n";

#[test]
fn reads_scalars_quotes_and_lists() {
    let text = "---\na: x # c\nb: \"q \\\"u\\\" \\\\ \\n # não\"\nc: 'it''s'\nd: [a, \"b, c\", 'd'] # c\ne:\n  - 1\n  - 2\nf: []\ng: O'Brien # c\n\"h\": 1\nurl: http://x/#a\n---\n";
    assert_eq!(get(text, "a"), Some(scalar("x")));
    assert_eq!(get(text, "b"), Some(scalar("q \"u\" \\ \n # não")));
    assert_eq!(get(text, "c"), Some(scalar("it's")));
    assert_eq!(get(text, "d"), Some(list(&["a", "b, c", "d"])));
    assert_eq!(get(text, "e"), Some(list(&["1", "2"])));
    assert_eq!(get(text, "f"), Some(list(&[])));
    assert_eq!(get(text, "g"), Some(scalar("O'Brien")));
    assert_eq!(get(text, "h"), Some(scalar("1")));
    assert_eq!(get(text, "url"), Some(scalar("http://x/#a")));
    assert_eq!(get(text, "z"), None);
}

#[test]
fn nulls_and_unsupported_shapes() {
    assert_eq!(get(NOTE, "empty"), None);
    assert_eq!(get("---\na: ~\nb: null\n---\n", "a"), None);
    assert_eq!(get(NOTE, "meta"), Some(Value::Unsupported));
    for text in [
        "---\na: |\n  x\n---\n",
        "---\na: {b: 1}\n---\n",
        "---\na: [1,\n 2]\n---\n",
        "---\na: um\n  dois\n---\n",
    ] {
        assert_eq!(get(text, "a"), Some(Value::Unsupported), "{text}");
    }
    // chave indentada não é chave do topo
    assert_eq!(get(NOTE, "a"), None);
    assert_eq!(get(NOTE, "title"), Some(scalar("Reunião: ção")));
    assert_eq!(get(NOTE, "tags"), Some(list(&["um", "dois, três"])));
}

#[test]
fn no_block_or_unterminated_block_has_no_keys() {
    for text in ["", "a: 1\n", "---\na: 1\n", "texto\n---\na: 1\n---\n"] {
        assert_eq!(get(text, "a"), None, "{text:?}");
        assert_eq!(body(text), text);
    }
    assert_eq!(body(NOTE), "corpo\r\nstart: não mexer\r\n");
    assert_eq!(body("---\n---"), "");
}

#[test]
fn updating_one_key_changes_only_its_lines() {
    let out = set(NOTE, "start", Some(&scalar("2026-12-10T09:00")));
    assert_eq!(
        out,
        NOTE.replace(
            "start: 2026-12-09T10:00 # manhã",
            "start: 2026-12-10T09:00 # manhã"
        )
    );
    let out = set(NOTE, "tags", Some(&list(&["três"])));
    assert_eq!(
        out,
        NOTE.replace(
            "tags:\r\n- um\r\n# meio\r\n- \"dois, três\"\r\n",
            "tags:\r\n- três\r\n# meio\r\n"
        )
    );
}

#[test]
fn unchanged_value_does_not_rewrite() {
    let text = "---\na:    \"x\"\nb: [1,2]\n---\n";
    assert_eq!(set(text, "a", Some(&scalar("x"))), text);
    assert_eq!(set(text, "b", Some(&list(&["1", "2"]))), text);
    assert_eq!(set(text, "z", None), text);
}

#[test]
fn adds_removes_and_keeps_styles() {
    let text = "---\r\nb: 'v'\r\nc: [1]\r\n---\r\ncorpo";
    assert_eq!(
        set(text, "a", Some(&scalar("n"))),
        "---\r\nb: 'v'\r\nc: [1]\r\na: n\r\n---\r\ncorpo"
    );
    assert_eq!(
        set(text, "b", Some(&scalar("d'e"))),
        "---\r\nb: 'd''e'\r\nc: [1]\r\n---\r\ncorpo"
    );
    assert_eq!(
        set(text, "c", Some(&list(&["1", "2"]))),
        "---\r\nb: 'v'\r\nc: [1, 2]\r\n---\r\ncorpo"
    );
    assert_eq!(set(text, "b", None), "---\r\nc: [1]\r\n---\r\ncorpo");
    assert_eq!(
        set(NOTE, "tags", None),
        NOTE.replace(
            "tags:\r\n- um\r\n# meio\r\n- \"dois, três\"\r\n",
            "# meio\r\n"
        )
    );
}

#[test]
fn creates_the_block_when_missing() {
    assert_eq!(set("", "a", Some(&scalar("1"))), "---\na: 1\n---\n");
    assert_eq!(
        set("\u{feff}corpo\r\n", "a", Some(&scalar("1"))),
        "\u{feff}---\r\na: 1\r\n---\r\ncorpo\r\n"
    );
    assert_eq!(
        set("---\ncorpo", "a", Some(&scalar("1"))),
        "---\na: 1\n---\n---\ncorpo"
    );
}

#[test]
fn values_that_need_quoting_round_trip() {
    for v in [
        "",
        " x ",
        "a: b",
        "a #b",
        "[x]",
        "- x",
        "-",
        "null",
        "\"q\"",
        "'q'",
        "a\nb\\",
        "x:",
        "#y",
        "ção, é",
        "-5",
        "http://a",
    ] {
        let out = set("---\n---\n", "k", Some(&scalar(v)));
        assert_eq!(get(&out, "k"), Some(scalar(v)), "{out:?}");
        let out = set("---\n---\n", "k", Some(&list(&[v, "z"])));
        assert_eq!(get(&out, "k"), Some(list(&[v, "z"])), "{out:?}");
    }
}

#[test]
fn a_comment_on_a_key_without_inline_value_keeps_its_space() {
    let text = "---\ntags: # c\n- a\nstart: # d\n---\n";
    assert_eq!(
        set(text, "tags", Some(&list(&["b"]))),
        "---\ntags: # c\n- b\nstart: # d\n---\n"
    );
    assert_eq!(
        set(text, "start", Some(&scalar("1"))),
        "---\ntags: # c\n- a\nstart: 1 # d\n---\n"
    );
}

#[test]
fn properties_follow_the_file_and_refuse_what_they_would_hide() {
    let text = "---
title: \"Ação\"
# nota
tags:
- a
- b
vazia:
mapa:
  x: 1
  y: 2
---
corpo
";
    let found = properties(text).unwrap();
    let keys: Vec<&str> = found.iter().map(|p| p.key.as_str()).collect();
    assert_eq!(keys, ["title", "tags", "vazia", "mapa"]);
    assert_eq!(found[0].value, Some(scalar("Ação")));
    assert_eq!(found[1].value, Some(list(&["a", "b"])));
    assert_eq!(found[2].value, None);
    assert_eq!(found[3].value, Some(Value::Unsupported));
    assert_eq!(
        found[3].raw,
        "x: 1
y: 2"
    );

    assert_eq!(
        properties(
            "corpo
"
        ),
        None
    );
    assert_eq!(
        properties(
            "---
a: 1
linha solta
---
"
        ),
        None
    );
    assert_eq!(
        properties(
            "---
---
"
        ),
        Some(Vec::new())
    );
}
