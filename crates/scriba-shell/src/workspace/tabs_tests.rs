use scriba_core::vault::VaultPath;

use super::is_under;

fn path(value: &str) -> VaultPath {
    VaultPath::new(value).unwrap()
}

#[test]
fn a_path_is_under_itself_and_its_folders() {
    assert!(is_under(&path("a/b.md"), &path("a")));
    assert!(is_under(&path("A/b.md"), &path("a")));
    assert!(is_under(&path("a/b.md"), &path("a/b.md")));
    assert!(!is_under(&path("ab/c.md"), &path("a")));
}
