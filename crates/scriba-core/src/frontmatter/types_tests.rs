use super::*;

fn scalar(v: &str) -> Value {
    Value::Scalar(v.into())
}

fn list(v: &[&str]) -> Value {
    Value::List(v.iter().map(|s| (*s).to_owned()).collect())
}

#[test]
fn infers_each_type() {
    assert_eq!(infer("status", &scalar("andamento")), PropertyType::Text);
    assert_eq!(infer("x", &list(&["a"])), PropertyType::List);
    assert_eq!(infer("horas", &scalar("12")), PropertyType::Number);
    assert_eq!(infer("n", &scalar("-1.5")), PropertyType::Number);
    assert_eq!(infer("publicado", &scalar("false")), PropertyType::Checkbox);
    assert_eq!(infer("prazo", &scalar("2026-12-15")), PropertyType::Date);
    assert_eq!(
        infer("start", &scalar("2026-12-09T10:00")),
        PropertyType::Datetime
    );
    assert_eq!(infer("end", &scalar("2026-12-09")), PropertyType::Date);
    assert_eq!(infer("start", &scalar("amanhã")), PropertyType::Text);
    assert_eq!(infer("m", &Value::Unsupported), PropertyType::Text);
}

#[test]
fn known_keys_follow_their_format() {
    assert_eq!(infer("tags", &scalar("a")), PropertyType::List);
    assert_eq!(infer("aliases", &scalar("12")), PropertyType::List);
    assert_eq!(
        infer("repeat", &scalar("every 2 weeks")),
        PropertyType::Text
    );
    assert_eq!(infer("reminder", &scalar("10")), PropertyType::Number);
    assert_eq!(infer("reminder", &list(&["10", "60"])), PropertyType::List);
}

#[test]
fn check_refuses_values_of_another_type() {
    assert!(check(PropertyType::Number, &scalar("12")));
    assert!(!check(PropertyType::Number, &scalar("doze")));
    assert!(!check(PropertyType::Number, &scalar("inf")));
    assert!(check(PropertyType::Checkbox, &scalar("True")));
    assert!(!check(PropertyType::Checkbox, &scalar("tRuE")));
    assert!(!check(PropertyType::Checkbox, &scalar("sim")));
    assert!(check(PropertyType::Date, &scalar("2026-12-15")));
    assert!(!check(PropertyType::Date, &scalar("2026-12-15T10:00")));
    assert!(check(PropertyType::Datetime, &scalar("2026-12-15 10:00")));
    assert!(!check(PropertyType::Datetime, &scalar("2026-12-15")));
    assert!(check(PropertyType::Text, &scalar("12")));
    assert!(!check(PropertyType::Text, &list(&["a"])));
    assert!(check(PropertyType::List, &list(&["a"])));
    assert!(check(PropertyType::List, &scalar("a")));
    assert!(!check(PropertyType::Number, &list(&["1"])));
}

#[test]
fn formats_canonical_forms() {
    assert_eq!(
        format(PropertyType::Checkbox, "TRUE").as_deref(),
        Some("true")
    );
    assert_eq!(
        format(PropertyType::Number, "1.50").as_deref(),
        Some("1.50")
    );
    assert_eq!(
        format(PropertyType::Date, "2026-12-15").as_deref(),
        Some("2026-12-15")
    );
    assert_eq!(
        format(PropertyType::Datetime, "2026-12-09 10:00:30").as_deref(),
        Some("2026-12-09T10:00")
    );
    assert_eq!(format(PropertyType::Number, "x"), None);
    assert_eq!(format(PropertyType::List, "a"), None);
}

#[test]
fn example_note_types() {
    let note =
        "---\nstatus: andamento\ntags: [a]\nprazo: 2026-12-15\npublicado: false\nhoras: 12\n---\n";
    let types: Vec<_> = properties(note)
        .unwrap()
        .iter()
        .map(|p| infer(&p.key, p.value.as_ref().unwrap()))
        .collect();
    use PropertyType::*;
    assert_eq!(types, [Text, List, Date, Checkbox, Number]);
}

#[test]
fn serializes_snake_case() {
    assert_eq!(
        serde_json::to_string(&PropertyType::Datetime).unwrap(),
        "\"datetime\""
    );
    let ty: PropertyType = serde_json::from_str("\"checkbox\"").unwrap();
    assert_eq!(ty, PropertyType::Checkbox);
}

#[test]
fn infer_then_check_holds() {
    for (k, v) in [
        ("tags", scalar("a")),
        ("aliases", scalar("Foo")),
        ("x", list(&["a"])),
    ] {
        assert!(check(infer(k, &v), &v));
    }
    let note = "---\nstatus: a\ntags: b\nprazo: 2026-12-15\npublicado: false\nhoras: 12\n---\n";
    for p in properties(note).unwrap() {
        let v = p.value.unwrap();
        assert!(check(infer(&p.key, &v), &v));
    }
}

#[test]
fn event_keys_only_get_readable_types() {
    assert_eq!(infer("start", &scalar("12")), PropertyType::Text);
    assert_eq!(infer("end", &scalar("true")), PropertyType::Text);
    assert_eq!(infer("reminder", &scalar("1.5")), PropertyType::Text);
    assert_eq!(infer("reminder", &scalar("-1")), PropertyType::Text);
}
