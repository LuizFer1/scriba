use super::{Filter, Shortcut};

fn shortcut(keys: &[&str], changed: bool) -> Shortcut {
    Shortcut {
        command: "tab.close",
        group: 1,
        name: "Café Zürich".into(),
        keys: keys.iter().map(|keys| (*keys).to_owned()).collect(),
        changed,
        off: None,
        lost: None,
    }
}

#[test]
fn a_shortcut_is_found_by_name_id_or_keys() {
    let close = shortcut(&["Ctrl+W"], false);
    for query in [
        "",
        "cafe",
        "CAFÉ ZÜRICH",
        "tab.close",
        "ctrl w",
        "Ctrl+W",
        "ctrlw",
    ] {
        assert!(close.shows(Filter::All, query), "{query}");
    }
    assert!(!close.shows(Filter::All, "ctrl q"));
}

#[test]
fn the_filters_keep_changed_or_unbound_commands() {
    let (bound, unbound) = (shortcut(&["Ctrl+W"], true), shortcut(&[], false));
    assert!(bound.shows(Filter::Changed, ""));
    assert!(!unbound.shows(Filter::Changed, ""));
    assert!(unbound.shows(Filter::Unbound, ""));
    assert!(!bound.shows(Filter::Unbound, ""));
    let mut off = shortcut(&[], false);
    off.off = Some("search");
    assert!(off.shows(Filter::All, ""));
    assert!(!off.shows(Filter::Unbound, ""));
}
