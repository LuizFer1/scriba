//! O ícone que um manifesto pede pelo nome.

use gpui_kit::assets::IconName;

/// Um nome do Lucide (`book-open-check`); um desconhecido vira o de plugin.
pub fn icon(name: &str) -> IconName {
    let path = format!("icons/{name}.svg");
    let known = IconName::ALL.iter().find(|icon| icon.path() == path);
    known.copied().unwrap_or(IconName::Puzzle)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_becomes_an_icon() {
        assert_eq!(icon("book-open-check"), IconName::BookOpenCheck);
        assert_eq!(icon("nada disso"), IconName::Puzzle);
        assert_eq!(icon(""), IconName::Puzzle);
    }
}
