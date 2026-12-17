use super::*;

fn p(path: &str) -> VaultPath {
    VaultPath::new(path).unwrap()
}

fn index(notes: &[(&str, &str)]) -> LinkIndex {
    let mut index = LinkIndex::default();
    for (path, content) in notes {
        if p(path).is_note() {
            index.update_note(&p(path), content);
        } else {
            index.add_file(&p(path));
        }
    }
    index
}

fn targets(content: &str) -> Vec<(String, Option<String>, Option<String>, bool)> {
    extract(content)
        .links
        .into_iter()
        .map(|l| (l.target, l.fragment, l.alias, l.embed))
        .collect()
}

fn s(text: &str) -> Option<String> {
    Some(text.to_owned())
}

fn tag_names(content: &str) -> Vec<String> {
    extract(content).tags.into_iter().map(|t| t.name).collect()
}

mod blocks;
mod complete;
mod extract;
mod incremental;
mod merge;
mod rename;
mod resolve;
mod write;

#[test]
fn percent_decode_keeps_invalid_sequences() {
    assert_eq!(percent_decode("a%20b"), "a b");
    assert_eq!(percent_decode("a%zzb"), "a%zzb");
    assert_eq!(percent_decode("a%"), "a%");
    assert_eq!(percent_decode("a%2"), "a%2");
    assert_eq!(percent_decode("%ff"), "%ff");
}

#[test]
fn percent_decode_strict_refuses_invalid_input() {
    assert_eq!(percent_decode_strict("a%20b+c").as_deref(), Some("a b+c"));
    assert_eq!(percent_decode_strict("a%zz"), None);
    assert_eq!(percent_decode_strict("a%"), None);
    assert_eq!(percent_decode_strict("%ff"), None);
}
