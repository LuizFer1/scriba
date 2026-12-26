use super::*;

fn expr(text: &str) -> Filter {
    Filter::Expr(text.to_string())
}

#[test]
fn nested_or_and_not_from_help() {
    let base = parse(
        r#"filters:
  or:
    - file.hasTag("tag")
    - and:
        - file.hasTag("book")
        - file.hasLink("Textbook")
    - not:
        - file.hasTag("book")
        - file.inFolder("Required Reading")
"#,
    )
    .unwrap();
    let expected = Filter::Or(vec![
        expr("file.hasTag(\"tag\")"),
        Filter::And(vec![
            expr("file.hasTag(\"book\")"),
            expr("file.hasLink(\"Textbook\")"),
        ]),
        Filter::Not(vec![
            expr("file.hasTag(\"book\")"),
            expr("file.inFolder(\"Required Reading\")"),
        ]),
    ]);
    assert_eq!(base.filters, Some(expected));
    assert!(base.views.is_empty());
}

#[test]
fn view_with_order_group_by_and_summaries_from_help() {
    let base = parse(
        r#"views:
  - type: table
    name: "My table"
    limit: 10
    groupBy:
      property: note.age
      direction: DESC
    summaries:
      note.age: Average
    order:
      - file.name
      - note["Due date"]
      - age
"#,
    )
    .unwrap();
    let view = &base.views[0];
    assert_eq!(view.kind, ViewKind::Table);
    assert_eq!(view.name, "My table");
    assert_eq!(view.limit, Some(10));
    assert_eq!(
        view.summaries,
        vec![(PropertyRef::Note("age".into()), "Average".to_string())]
    );
    let group = view.group_by.as_ref().unwrap();
    assert_eq!(group.property, PropertyRef::Note("age".into()));
    assert_eq!(group.direction, Direction::Desc);
    assert_eq!(
        view.order,
        vec![
            PropertyRef::File("name".into()),
            PropertyRef::Note("Due date".into()),
            PropertyRef::Note("age".into()),
        ]
    );
}

#[test]
fn document_example_with_active_view() {
    let base = parse(
        r#"filters:
  and:
    - file.inFolder("Projetos")
formulas:
  dias: "today() - date(due)"
summaries:
  custom: "values.sum()"
properties:
  status:
    displayName: Situação
  formula.dias:
    displayName: Dias
views:
  - type: cards
    name: Ativos
    filters:
      and:
        - 'status == "ativo"'
    sort:
      - property: file.name
        direction: DESC
  - type: map
    name: Mapa
"#,
    )
    .unwrap();
    assert_eq!(
        base.filters,
        Some(Filter::And(vec![expr("file.inFolder(\"Projetos\")")]))
    );
    assert_eq!(base.formulas, vec!["dias"]);
    assert_eq!(base.summaries, vec!["custom"]);
    assert_eq!(
        base.properties,
        vec![
            (
                PropertyRef::Note("status".into()),
                Some("Situação".to_string())
            ),
            (
                PropertyRef::Formula("dias".into()),
                Some("Dias".to_string())
            ),
        ]
    );
    let ativos = &base.views[0];
    assert_eq!(
        (ativos.kind.clone(), ativos.name.as_str()),
        (ViewKind::Cards, "Ativos")
    );
    assert_eq!(
        ativos.filters,
        Some(Filter::And(vec![expr("status == \"ativo\"")]))
    );
    assert_eq!(
        ativos.sort,
        vec![SortKey {
            property: PropertyRef::File("name".into()),
            direction: Direction::Desc
        }]
    );
    assert_eq!(base.views[1].kind, ViewKind::Other("map".to_string()));
}

#[test]
fn malformed_yaml_reports_line() {
    let err = parse("views:\n  - type: table\n  name: [oops\n").unwrap_err();
    assert!(err.line >= 3, "linha {}", err.line);
    assert!(matches!(err.kind, BaseErrorKind::Yaml(_)));
}

#[test]
fn empty_file_is_base_without_views() {
    assert_eq!(parse("").unwrap(), Base::default());
    assert_eq!(parse("\n# só comentário\n").unwrap(), Base::default());
}

#[test]
fn unknown_keys_are_ignored_and_scalar_root_fails() {
    let base = parse("misterio: 1\nviews:\n  - type: list\n    x: y\n").unwrap();
    assert_eq!(base.views[0].kind, ViewKind::List);
    assert!(parse("só texto").is_err());
}

#[test]
fn property_ref_forms() {
    assert_eq!(PropertyRef::parse("note.x"), PropertyRef::Note("x".into()));
    assert_eq!(PropertyRef::parse("x"), PropertyRef::Note("x".into()));
    assert_eq!(
        PropertyRef::parse("note[\"x y\"]"),
        PropertyRef::Note("x y".into())
    );
    assert_eq!(
        PropertyRef::parse("file.mtime"),
        PropertyRef::File("mtime".into())
    );
    assert_eq!(
        PropertyRef::parse("formula.f"),
        PropertyRef::Formula("f".into())
    );
}

fn filter_error(filters: &str) -> BaseErrorKind {
    parse(&format!("filters:{filters}\n")).unwrap_err().kind
}

#[test]
fn unknown_filter_structure_is_error() {
    let bad = [
        " {xor: [a]}",
        "\n  and:\n    - status: ativo",
        " {not: 'a == 1'}",
        " {and: 'a == 1'}",
        "\n  and: [a == 1]\n  or: [b == 2]",
        "\n  and:\n    - 3",
    ];
    for filters in bad {
        assert_eq!(
            filter_error(filters),
            BaseErrorKind::InvalidFilter,
            "{filters}"
        );
    }
    let view = "views:\n  - type: table\n    filters: {xor: [a]}\n";
    assert_eq!(parse(view).unwrap_err().kind, BaseErrorKind::InvalidFilter);
}
