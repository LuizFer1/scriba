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

mod extract;
mod incremental;
mod rename;
mod resolve;
