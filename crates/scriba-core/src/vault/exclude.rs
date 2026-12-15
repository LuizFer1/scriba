//! Pastas que a busca e o quick switcher não mostram (D40).

use super::VaultPath;

/// Pastas escritas pelo usuário: sem distinguir maiúsculas, sem barras nas
/// pontas, e só pastas inteiras (`a` não exclui `ab/`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExcludedFolders(Vec<String>);

impl ExcludedFolders {
    pub fn new(folders: &[String]) -> Self {
        let inside = |folder: &String| {
            let name = folder.trim().trim_matches(['/', '\\']).to_lowercase();
            (!name.is_empty()).then(|| format!("{name}/"))
        };
        Self(folders.iter().filter_map(inside).collect())
    }

    pub fn contains(&self, path: &VaultPath) -> bool {
        let path = path.as_str().to_lowercase();
        self.0.iter().any(|folder| path.starts_with(folder))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn excluded(folders: &[&str], path: &str) -> bool {
        let folders: Vec<String> = folders.iter().map(|f| (*f).to_owned()).collect();
        ExcludedFolders::new(&folders).contains(&VaultPath::new(path).unwrap())
    }

    #[test]
    fn excluded_folders_match_whole_folders_only() {
        assert!(excluded(&["a"], "a/x.md"));
        assert!(excluded(&["A"], "a/b/x.md"));
        assert!(excluded(&["/a/b/"], "A/B/x.md"));
        assert!(!excluded(&["a"], "ab/x.md"));
        assert!(!excluded(&["a/b"], "a/x.md"));
        assert!(!excluded(&["a"], "x.md"));
        assert!(!excluded(&["", " / "], "x.md"));
    }
}
