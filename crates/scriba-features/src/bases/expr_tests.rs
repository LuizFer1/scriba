use super::*;

fn p(text: &str) -> Expr {
    parse_expr(text).unwrap()
}

fn prop(name: &str) -> Box<Expr> {
    Box::new(Expr::Prop(PropertyRef::Note(name.into())))
}

fn unsupported(text: &str) -> bool {
    matches!(parse_expr(text), Err(ExprError::Unsupported(_)))
}

#[test]
fn literals() {
    assert_eq!(p("'a b'"), Expr::Str("a b".into()));
    assert_eq!(p("12.5"), Expr::Num(12.5));
    assert_eq!(p("-3"), Expr::Num(-3.0));
    assert_eq!(p("true"), Expr::Bool(true));
    assert_eq!(p("false"), Expr::Bool(false));
    assert_eq!(p("null"), Expr::Null);
}

#[test]
fn quotes_and_escapes() {
    assert_eq!(p(r#""it's""#), Expr::Str("it's".into()));
    assert_eq!(p(r"'it\'s'"), Expr::Str("it's".into()));
    assert_eq!(p(r#""say \"hi\"""#), Expr::Str("say \"hi\"".into()));
}

#[test]
fn unterminated_string_is_syntax_error() {
    assert!(matches!(parse_expr("\"abc"), Err(ExprError::Syntax(_))));
    assert!(matches!(parse_expr("'abc\\"), Err(ExprError::Syntax(_))));
}

#[test]
fn property_refs() {
    assert_eq!(p("status"), *prop("status"));
    assert_eq!(p("note.status"), *prop("status"));
    assert_eq!(p("file.name"), Expr::Prop(PropertyRef::File("name".into())));
}

#[test]
fn comparison_operators() {
    let ops = [
        ("==", CmpOp::Eq),
        ("!=", CmpOp::Ne),
        (">", CmpOp::Gt),
        (">=", CmpOp::Ge),
        ("<", CmpOp::Lt),
        ("<=", CmpOp::Le),
    ];
    for (text, op) in ops {
        let expected = Expr::Cmp(prop("age"), op, Box::new(Expr::Num(3.0)));
        assert_eq!(p(&format!("age {text} 3")), expected);
    }
}

#[test]
fn not_binds_tighter_than_and_and_and_than_or() {
    let (a, b, c) = (prop("a"), prop("b"), prop("c"));
    let not_a = Box::new(Expr::Not(a));
    assert_eq!(p("!a && b"), Expr::And(not_a, b.clone()));
    assert_eq!(
        p("a || b && c"),
        Expr::Or(prop("a"), Box::new(Expr::And(b, c)))
    );
}

#[test]
fn parentheses_override_precedence() {
    let or = Expr::Or(prop("a"), prop("b"));
    assert_eq!(p("(a || b) && c"), Expr::And(Box::new(or), prop("c")));
    assert_eq!(p("!(a)"), Expr::Not(prop("a")));
}

#[test]
fn file_functions() {
    assert_eq!(
        p("file.inFolder(\"Projetos\")"),
        Expr::InFolder("Projetos".into())
    );
    assert_eq!(
        p("file.hasTag('a', \"b\")"),
        Expr::HasTag(vec!["a".into(), "b".into()])
    );
    assert!(matches!(
        parse_expr("file.inFolder(1)"),
        Err(ExprError::Syntax(_))
    ));
    assert!(unsupported("file.hasLink(\"x\")"));
}

#[test]
fn contains_and_is_empty() {
    assert_eq!(
        p("tags.contains(\"x\")"),
        Expr::Contains(prop("tags"), Box::new(Expr::Str("x".into())))
    );
    assert_eq!(p("title.isEmpty()"), Expr::IsEmpty(prop("title")));
    assert_eq!(
        p("!title.isEmpty()"),
        Expr::Not(Box::new(Expr::IsEmpty(prop("title"))))
    );
}

#[test]
fn unsupported_syntax() {
    for text in [
        "formula.x",
        "formula.x > 1",
        "price * 2",
        "a + 1",
        "a - 1",
        "if(a, 1, 2)",
        "date(\"2020-01-01\")",
        "today()",
        "now()",
        "a.lower()",
        "a[0]",
        "this.status",
        "author == this.author",
        "tags.length",
        "file.tags.length > 0",
        "a.b",
        "file.foo",
        "\"x\".length",
        "note[1]",
    ] {
        assert!(unsupported(text), "{text}");
    }
}

#[test]
fn malformed_text_is_syntax_error() {
    for text in [
        "",
        "a &&",
        "(a",
        "a b",
        "a = 1",
        "a.contains(",
        "@",
        "a == 1 == 2",
    ] {
        assert!(
            matches!(parse_expr(text), Err(ExprError::Syntax(_))),
            "{text}"
        );
    }
}

#[test]
fn bracket_note_reference() {
    assert_eq!(
        p("note[\"due date\"] > 3"),
        Expr::Cmp(prop("due date"), CmpOp::Gt, Box::new(Expr::Num(3.0)))
    );
    assert_eq!(p("note['x']"), *prop("x"));
}

#[test]
fn bang_versus_not_equal() {
    let ne = Expr::Cmp(prop("a"), CmpOp::Ne, prop("b"));
    assert_eq!(p("a != b"), ne);
    assert_eq!(
        p("!a != b"),
        Expr::Cmp(Box::new(Expr::Not(prop("a"))), CmpOp::Ne, prop("b"))
    );
}

#[test]
fn file_fields_and_methods_on_refs() {
    for f in ["name", "path", "folder", "mtime", "ctime", "tags"] {
        assert_eq!(
            p(&format!("file.{f}")),
            Expr::Prop(PropertyRef::File(f.into()))
        );
    }
    assert_eq!(
        p("file.tags.contains(\"x\")"),
        Expr::Contains(
            Box::new(Expr::Prop(PropertyRef::File("tags".into()))),
            Box::new(Expr::Str("x".into()))
        )
    );
    assert_eq!(p("note.status.isEmpty()"), Expr::IsEmpty(prop("status")));
    assert_eq!(p("note[\"x\"].isEmpty()"), Expr::IsEmpty(prop("x")));
    assert!(matches!(
        parse_expr("note[\"x\""),
        Err(ExprError::Syntax(_))
    ));
    assert!(matches!(parse_expr("a == 1]"), Err(ExprError::Syntax(_))));
}
