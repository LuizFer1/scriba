use super::*;

fn p(path: &str) -> VaultPath {
    VaultPath::new(path).unwrap()
}

#[test]
fn open_example() {
    let request = parse("scriba://open?vault=Notas&file=Projeto%20Atlas").unwrap();
    assert_eq!(request.vault, "Notas");
    assert_eq!(
        request.action,
        LinkAction::Open {
            file: p("Projeto Atlas")
        }
    );
}

#[test]
fn scheme_and_action_ignore_case() {
    assert!(parse("SCRIBA://Open?vault=a&file=b").is_ok());
}

#[test]
fn new_with_and_without_content() {
    let full = parse("scriba://new?vault=V&name=a%2Fb.md&content=x+y%26z").unwrap();
    assert_eq!(
        full.action,
        LinkAction::New {
            name: p("a/b.md"),
            content: Some("x+y&z".into())
        }
    );
    let bare = parse("scriba://new?vault=V&name=a").unwrap();
    assert_eq!(
        bare.action,
        LinkAction::New {
            name: p("a"),
            content: None
        }
    );
}

#[test]
fn task_with_options() {
    let request = parse("scriba://task?vault=V&text=Pagar&note=Dia&due=2026-12-31").unwrap();
    assert_eq!(
        request.action,
        LinkAction::Task {
            text: "Pagar".into(),
            note: Some(p("Dia")),
            due: Some("2026-12-31".into())
        }
    );
    assert!(parse("scriba://task?vault=V&text=x").is_ok());
}

#[test]
fn rejects_repeated_missing_and_unknown() {
    assert_eq!(
        parse("scriba://open?vault=V&file=a&file=b"),
        Err(UriError::Repeated("file".into()))
    );
    assert_eq!(
        parse("scriba://open?vault=V"),
        Err(UriError::Missing("file"))
    );
    assert_eq!(
        parse("scriba://open?file=a"),
        Err(UriError::Missing("vault"))
    );
    assert_eq!(
        parse("scriba://open?vault=V&file=a&x=1"),
        Err(UriError::Unknown("x".into()))
    );
}

#[test]
fn rejects_invalid_encoding() {
    for bad in ["%zz", "%ff", "a%"] {
        let link = format!("scriba://open?vault=V&file={bad}");
        assert!(
            matches!(parse(&link), Err(UriError::BadEncoding(_))),
            "{bad}"
        );
    }
    for link in [
        "scriba://open?vault=V&file=a%00b",
        "scriba://task?vault=V&text=a%00b",
        "scriba://task?vault=V%00&text=a",
    ] {
        assert!(
            matches!(parse(link), Err(UriError::BadEncoding(_))),
            "{link}"
        );
    }
}

#[test]
fn rejects_dot_vault_and_empty_note() {
    for vault in ["..", ".", " . "] {
        let link = format!("scriba://open?vault={vault}&file=a");
        assert_eq!(
            parse(&link),
            Err(UriError::InvalidValue("vault")),
            "{vault}"
        );
    }
    assert_eq!(
        parse("scriba://task?vault=V&text=a&note="),
        Err(UriError::InvalidValue("note"))
    );
}

#[test]
fn rejects_unsafe_paths() {
    for file in [
        "%2e%2e%2fx",
        "../x",
        "%2Fetc%2Fx",
        "/etc/x",
        "C%3A%2Fx",
        "C:/x",
    ] {
        let link = format!("scriba://open?vault=V&file={file}");
        assert_eq!(parse(&link), Err(UriError::InvalidValue("file")), "{file}");
    }
    assert_eq!(
        parse("scriba://open?vault=a%2Fb&file=x"),
        Err(UriError::InvalidValue("vault"))
    );
}

#[test]
fn rejects_wrong_scheme_and_action() {
    assert_eq!(
        parse("http://open?vault=V&file=a"),
        Err(UriError::BadScheme)
    );
    assert_eq!(
        parse("scriba:open?vault=V&file=a"),
        Err(UriError::BadScheme)
    );
    assert_eq!(
        parse("scriba://delete?vault=V"),
        Err(UriError::UnknownAction("delete".into()))
    );
}

#[test]
fn rejects_oversized_link() {
    let link = format!(
        "scriba://new?vault=V&name=a&content={}",
        "x".repeat(MAX_LINK_BYTES)
    );
    assert_eq!(parse(&link), Err(UriError::TooLong));
}
