use std::fs;

use tempfile::TempDir;

use super::*;

fn vault() -> (TempDir, Vault) {
    let dir = TempDir::new().unwrap();
    let vault = Vault::open(dir.path()).unwrap();
    (dir, vault)
}

fn p(path: &str) -> VaultPath {
    VaultPath::new(path).unwrap()
}

fn put(dir: &TempDir, path: &str, bytes: &[u8]) {
    let full = dir.path().join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, bytes).unwrap();
}

fn get(dir: &TempDir, path: &str) -> Vec<u8> {
    fs::read(dir.path().join(path)).unwrap()
}

#[test]
fn rejects_paths_that_escape_the_vault() {
    for path in [
        "",
        "..",
        "../a.md",
        "a/../../b.md",
        "a/..",
        "/etc/passwd",
        "a\0b",
    ] {
        assert!(VaultPath::new(path).is_err(), "{path:?}");
    }
    if cfg!(windows) {
        for path in [
            "C:/x.md",
            "C:x.md",
            "\\x.md",
            "..\\x.md",
            "a.md:stream",
            ".. /x",
        ] {
            assert!(VaultPath::new(path).is_err(), "{path:?}");
        }
    }
}

#[test]
fn normalizes_paths() {
    assert_eq!(p("./a//b/./c.md").as_str(), "a/b/c.md");
    assert_eq!(p("Pasta/Ação.md").name(), "Ação.md");
    assert_eq!(p("Pasta/Ação.md").stem(), "Ação");
    assert_eq!(p("Pasta/Ação.md").parent().unwrap().as_str(), "Pasta");
    assert_eq!(p("a.md").parent(), None);
    assert!(p("a.MD").is_note());
    assert!(!p("a.png").is_note());
    assert!(p("x.BASE").is_base());
    assert!(!p("x.md").is_base() && !p("base").is_base());
}

#[test]
fn open_requires_an_existing_folder() {
    let dir = TempDir::new().unwrap();
    assert!(Vault::open(dir.path().join("missing")).is_err());
    put(&dir, "file", b"x");
    assert!(Vault::open(dir.path().join("file")).is_err());
}

#[test]
fn lists_tree_without_dot_folders() {
    let (dir, vault) = vault();
    put(&dir, "b.md", b"");
    put(&dir, "A.md", b"");
    put(&dir, "img/foto.png", b"");
    put(&dir, "Zeta/nota.md", b"");
    put(&dir, ".obsidian/app.json", b"{}");
    put(&dir, ".scriba/time/2026-01.md", b"");
    put(&dir, ".git/HEAD", b"");
    put(&dir, ".trash/old.md", b"");
    fs::create_dir(dir.path().join("vazia")).unwrap();

    let tree = vault.tree().unwrap();
    let names: Vec<_> = tree.iter().map(|e| e.path.as_str()).collect();
    // Pastas primeiro, depois arquivos, sem diferenciar maiúsculas.
    assert_eq!(names, ["img", "vazia", "Zeta", "A.md", "b.md"]);
    assert_eq!(tree[0].children[0].kind, EntryKind::File);
    assert_eq!(tree[2].children[0].kind, EntryKind::Note);

    let files: Vec<_> = vault.files().unwrap();
    let files: Vec<_> = files.iter().map(VaultPath::as_str).collect();
    assert_eq!(files, ["img/foto.png", "Zeta/nota.md", "A.md", "b.md"]);
}

fn touch(dir: &TempDir, path: &str, secs: u64) {
    let time = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
    let file = fs::File::options()
        .write(true)
        .open(dir.path().join(path))
        .unwrap();
    file.set_modified(time).unwrap();
}

#[test]
fn the_tree_sorts_by_name_modified_or_created_with_folders_first() {
    let (dir, vault) = vault();
    put(&dir, "a.md", b"");
    put(&dir, "b.md", b"");
    put(&dir, "c.md", b"");
    put(&dir, "pasta/x.md", b"");
    touch(&dir, "a.md", 1_000);
    touch(&dir, "b.md", 3_000);
    touch(&dir, "c.md", 2_000);
    let names = |order| -> Vec<String> {
        let tree = vault.tree_sorted(order).unwrap();
        tree.iter().map(|e| e.path.as_str().to_string()).collect()
    };
    assert_eq!(names(TreeSort::Name), ["pasta", "a.md", "b.md", "c.md"]);
    assert_eq!(names(TreeSort::Modified), ["pasta", "b.md", "c.md", "a.md"]);
    // A criação é a de agora para os três (ou a modificação, sem suporte): empate, por nome.
    let created = names(TreeSort::Created);
    assert_eq!(created[0], "pasta");
    assert_eq!(created.len(), 4);
}

#[test]
fn reads_and_strips_bom() {
    let (dir, vault) = vault();
    put(&dir, "a.md", "\u{feff}olá\r\n".as_bytes());
    let note = vault.read(&p("a.md")).unwrap();
    assert_eq!(note.content, "olá\r\n");
}

#[test]
fn refuses_non_utf8_notes() {
    let (dir, vault) = vault();
    put(&dir, "a.md", &[0x61, 0xff, 0xfe]);
    assert!(matches!(
        vault.read(&p("a.md")),
        Err(VaultError::NotUtf8(_))
    ));
}

#[test]
fn write_keeps_crlf_and_bom() {
    let (dir, vault) = vault();
    put(&dir, "a.md", "\u{feff}um\r\ndois\r\n".as_bytes());
    let note = vault.read(&p("a.md")).unwrap();
    vault
        .write(&p("a.md"), "um\r\ndois\ntrês\n", &note.stamp)
        .unwrap();
    assert_eq!(
        get(&dir, "a.md"),
        "\u{feff}um\r\ndois\r\ntrês\r\n".as_bytes()
    );
}

#[test]
fn write_keeps_lf() {
    let (dir, vault) = vault();
    put(&dir, "a.md", b"um\ndois\n");
    let note = vault.read(&p("a.md")).unwrap();
    vault
        .write(&p("a.md"), "um\r\ntres\r\n", &note.stamp)
        .unwrap();
    assert_eq!(get(&dir, "a.md"), b"um\ntres\n");
}

#[test]
fn write_leaves_mixed_line_endings_as_given() {
    let (dir, vault) = vault();
    put(&dir, "a.md", b"um\r\ndois\n");
    let note = vault.read(&p("a.md")).unwrap();
    vault
        .write(&p("a.md"), "um\r\ndois\ntres", &note.stamp)
        .unwrap();
    assert_eq!(get(&dir, "a.md"), b"um\r\ndois\ntres");
}

#[test]
fn unchanged_content_does_not_touch_the_file() {
    let (dir, vault) = vault();
    put(&dir, "a.md", b"um\r\n");
    let file = fs::File::options()
        .write(true)
        .open(dir.path().join("a.md"))
        .unwrap();
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    file.set_modified(old).unwrap();
    drop(file);

    let note = vault.read(&p("a.md")).unwrap();
    // Só a quebra de linha difere, e ela é convertida para o estilo do disco.
    let stamp = vault.write(&p("a.md"), "um\n", &note.stamp).unwrap();
    assert_eq!(stamp, note.stamp);
    let modified = fs::metadata(dir.path().join("a.md"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(modified, old);
}

#[test]
fn write_detects_external_change() {
    let (dir, vault) = vault();
    put(&dir, "a.md", b"base");
    let note = vault.read(&p("a.md")).unwrap();
    assert!(!vault.has_changed(&p("a.md"), &note.stamp).unwrap());
    put(&dir, "a.md", b"disk");
    assert!(vault.has_changed(&p("a.md"), &note.stamp).unwrap());

    let error = vault.write(&p("a.md"), "local", &note.stamp);
    assert!(matches!(error, Err(VaultError::Conflict(_))));
    assert_eq!(get(&dir, "a.md"), b"disk");
}

#[test]
fn write_detects_external_deletion() {
    let (dir, vault) = vault();
    put(&dir, "a.md", b"base");
    let note = vault.read(&p("a.md")).unwrap();
    fs::remove_file(dir.path().join("a.md")).unwrap();
    assert!(vault.has_changed(&p("a.md"), &note.stamp).unwrap());
    let error = vault.write(&p("a.md"), "local", &note.stamp);
    assert!(matches!(error, Err(VaultError::Conflict(_))));
    assert!(!dir.path().join("a.md").exists());
}

#[test]
fn write_returns_a_stamp_usable_for_the_next_write() {
    let (dir, vault) = vault();
    put(&dir, "a.md", b"1");
    let note = vault.read(&p("a.md")).unwrap();
    let stamp = vault.write(&p("a.md"), "2", &note.stamp).unwrap();
    vault.write(&p("a.md"), "3", &stamp).unwrap();
    assert_eq!(get(&dir, "a.md"), b"3");
    // Nenhum temporário sobra.
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
}

#[test]
fn writes_conflict_copy_next_to_the_note_without_overwriting() {
    let (dir, vault) = vault();
    put(&dir, "sub/a.md", b"disk");
    put(&dir, "sub/a (conflito).md", b"older");
    let written = vault
        .write_conflict_copy(&p("sub/a.md"), "a (conflito).md", "local")
        .unwrap();
    assert_eq!(written.as_str(), "sub/a (conflito) 2.md");
    assert_eq!(get(&dir, "sub/a (conflito).md"), b"older");
    assert_eq!(get(&dir, "sub/a (conflito) 2.md"), b"local");
    assert!(
        vault
            .write_conflict_copy(&p("sub/a.md"), "../x.md", "local")
            .is_err()
    );
}

/// Um nome que já existe no disco pode não valer para uma nota nova, mas a
/// cópia de conflito não pode falhar por isso.
#[test]
fn writes_conflict_copy_of_notes_with_unusual_names() {
    let (dir, vault) = vault();
    put(&dir, "C# [1].md", b"disk");
    let written = vault
        .write_conflict_copy(&p("C# [1].md"), "C# [1] (conflito).md", "local")
        .unwrap();
    assert_eq!(get(&dir, written.as_str()), b"local");
}

#[test]
fn creates_notes_and_folders() {
    let (dir, vault) = vault();
    vault.create_folder(&p("Pasta/Sub")).unwrap();
    vault.create_note(&p("Pasta/Sub/Nova.md"), "oi\n").unwrap();
    assert_eq!(get(&dir, "Pasta/Sub/Nova.md"), b"oi\n");
    assert!(matches!(
        vault.create_note(&p("Pasta/Sub/Nova.md"), ""),
        Err(VaultError::AlreadyExists(_))
    ));
    // Como no Obsidian, nomes que só diferem em maiúsculas colidem.
    assert!(matches!(
        vault.create_note(&p("Pasta/Sub/NOVA.md"), ""),
        Err(VaultError::AlreadyExists(_))
    ));
    assert!(matches!(
        vault.create_folder(&p("pasta")),
        Err(VaultError::AlreadyExists(_))
    ));
}

#[test]
fn refuses_names_that_are_not_portable() {
    let (_dir, vault) = vault();
    for name in [
        "a?.md",
        "a|b.md",
        "a#b.md",
        "a[1].md",
        "a^.md",
        "CON.md",
        "nul",
        "a./x.md",
        "x /a.md",
        ".oculta.md",
    ] {
        assert!(
            matches!(
                vault.create_note(&p(name), ""),
                Err(VaultError::InvalidName(_))
            ),
            "{name}"
        );
    }
}

#[test]
fn moves_notes_and_folders_without_overwriting() {
    let (dir, vault) = vault();
    put(&dir, "a.md", b"a");
    put(&dir, "b.md", b"b");
    put(&dir, "f/c.md", b"c");

    assert!(matches!(
        vault.move_to(&p("a.md"), &p("b.md")),
        Err(VaultError::AlreadyExists(_))
    ));
    assert_eq!(get(&dir, "b.md"), b"b");

    vault.move_to(&p("a.md"), &p("g/h/a.md")).unwrap();
    assert_eq!(get(&dir, "g/h/a.md"), b"a");

    vault.move_to(&p("f"), &p("g/f")).unwrap();
    assert_eq!(get(&dir, "g/f/c.md"), b"c");

    assert!(vault.move_to(&p("g"), &p("g/f/g")).is_err());
    assert!(matches!(
        vault.move_to(&p("nada.md"), &p("x.md")),
        Err(VaultError::NotFound(_))
    ));
}

#[test]
fn renames_changing_only_the_case() {
    let (dir, vault) = vault();
    put(&dir, "nota.md", b"x");
    vault.move_to(&p("nota.md"), &p("Nota.md")).unwrap();
    let names: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, ["Nota.md"]);
}

#[test]
fn deletes_notes_and_folders() {
    let (dir, vault) = vault();
    put(&dir, "a.md", b"a");
    put(&dir, "f/c.md", b"c");
    vault.delete(&p("a.md")).unwrap();
    vault.delete(&p("f")).unwrap();
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    assert!(matches!(
        vault.delete(&p("a.md")),
        Err(VaultError::NotFound(_))
    ));
}

#[cfg(unix)]
#[test]
fn refuses_symlinks_that_leave_the_vault() {
    let outside = TempDir::new().unwrap();
    put(&outside, "secret.md", b"s");
    let (dir, vault) = vault();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("out")).unwrap();
    assert!(matches!(
        vault.read(&p("out/secret.md")),
        Err(VaultError::OutsideVault(_))
    ));
    assert!(vault.create_note(&p("out/new.md"), "").is_err());
    assert!(vault.tree().unwrap().is_empty());
}

#[test]
fn allows_dot_folders_used_by_the_app() {
    let (dir, vault) = vault();
    // D16: os logs de tempo ficam em `.scriba/`, dentro do vault.
    vault
        .create_note(&p(".scriba/time/2026-12.md"), "x")
        .unwrap();
    vault.create_folder(&p(".trash")).unwrap();
    put(&dir, "a.md", b"a");
    vault.move_to(&p("a.md"), &p(".trash/a.md")).unwrap();
    assert_eq!(get(&dir, ".trash/a.md"), b"a");
    assert!(vault.tree().unwrap().is_empty());
}

#[test]
fn the_attachment_goes_where_each_mode_says() {
    use AttachmentLocation::*;
    let at = |note: &str, location, folder: &str| {
        attachment_path(&p(note), "a.png", location, folder).map(|path| path.to_string())
    };
    for note in ["n.md", "docs/n.md"] {
        assert_eq!(at(note, VaultRoot, "x").as_deref(), Some("a.png"));
        assert_eq!(
            at(note, Folder, "/Anexos/").as_deref(),
            Some("Anexos/a.png")
        );
    }
    assert_eq!(at("n.md", NoteFolder, "x").as_deref(), Some("a.png"));
    assert_eq!(
        at("docs/n.md", NoteFolder, "x").as_deref(),
        Some("docs/a.png")
    );
    assert_eq!(
        at("n.md", NoteSubfolder, "img").as_deref(),
        Some("img/a.png")
    );
    assert_eq!(
        at("docs/n.md", NoteSubfolder, "/img/").as_deref(),
        Some("docs/img/a.png")
    );
    for location in [Folder, NoteSubfolder] {
        for folder in ["", "/", "..", "../fora", "a/../../b"] {
            assert_eq!(at("docs/n.md", location, folder), None, "{folder:?}");
        }
    }
    assert_eq!(at("n.md", NoteFolder, "..").as_deref(), Some("a.png"));
    assert_eq!(attachment_path(&p("n.md"), "../a.png", VaultRoot, ""), None);
    assert_eq!(AttachmentLocation::default(), VaultRoot);
    assert_eq!(
        serde_json::from_str::<AttachmentLocation>("\"vault_root\"").unwrap(),
        VaultRoot
    );
    assert_eq!(
        at("n.md", Folder, "\\Anexos\\").as_deref(),
        Some("Anexos/a.png")
    );
    for name in ["", "."] {
        assert_eq!(attachment_path(&p("docs/n.md"), name, NoteFolder, ""), None);
    }
    assert_eq!(
        serde_json::to_string(&NoteSubfolder).unwrap(),
        "\"note_subfolder\""
    );
}

#[test]
fn forbidden_name_chars_are_refused() {
    for c in [':', '#', '/', '\u{7}'] {
        assert!(is_forbidden_name_char(c), "{c:?}");
    }
    for c in ['a', ' ', 'ç'] {
        assert!(!is_forbidden_name_char(c), "{c:?}");
    }
}

#[test]
fn find_note_resolves_like_a_wikilink() {
    let (dir, vault) = vault();
    for path in ["Ideia.md", "pasta/Plano.md", "a/b/Dup.md", "Dup.md"] {
        put(&dir, path, b"x");
    }
    let found = |name: &str| vault.find_note(name).unwrap();
    assert_eq!(found("Ideia"), Some(p("Ideia.md")));
    assert_eq!(found("Plano"), Some(p("pasta/Plano.md")));
    assert_eq!(found("pasta/Plano"), Some(p("pasta/Plano.md")));
    assert_eq!(found("pasta/plano.md"), Some(p("pasta/Plano.md")));
    assert_eq!(found("IDEIA"), Some(p("Ideia.md")));
    assert_eq!(found("Dup"), Some(p("Dup.md")));
    assert_eq!(found("ausente"), None);
    assert_eq!(found(""), None);
    put(&dir, "config.json", b"{}");
    put(&dir, "script.js", b"x");
    assert_eq!(found("config.json"), None);
    assert_eq!(found("script.js"), None);
}

#[test]
fn a_stamp_round_trips_through_its_token() {
    let stamp = stamp_of(b"conteudo");
    assert_eq!(FileStamp::from_token(&stamp.to_token()), Some(stamp));
    for bad in ["", "abc", "1-", "-1", "zz-01", "1-2-3x"] {
        assert_eq!(FileStamp::from_token(bad), None, "{bad}");
    }
}

#[test]
fn the_vault_key_is_the_same_for_relative_and_absolute_paths() {
    let (dir, vault) = vault();
    let absolute = vault_key(dir.path()).unwrap();
    let indirect = dir.path().join("sub").join("..");
    fs::create_dir(dir.path().join("sub")).unwrap();
    assert_eq!(vault_key(&indirect), Some(absolute.clone()));
    assert_eq!(vault.real_root().to_str(), Some(absolute.as_str()));
    let relative = std::path::absolute(".").unwrap();
    assert_eq!(vault_key(Path::new(".")), vault_key(&relative));
    assert_eq!(vault_key(&dir.path().join("falta")), None);
}

#[test]
fn can_move_checks_names_case_and_nesting() {
    let (dir, vault) = vault();
    put(&dir, "b.md", b"1");
    put(&dir, "c.md", b"2");
    put(&dir, "p/x.md", b"3");
    assert!(matches!(
        vault.can_move(&p("b.md"), &p("C.md")),
        Err(VaultError::AlreadyExists(_))
    ));
    assert!(vault.can_move(&p("b.md"), &p("B.md")).is_ok());
    assert!(matches!(
        vault.can_move(&p("p"), &p("p/q")),
        Err(VaultError::MoveIntoItself(_))
    ));
    assert!(matches!(
        vault.can_move(&p("b.md"), &p("x|y.md")),
        Err(VaultError::InvalidName(_))
    ));
}

fn dir_in(root: &TempDir, path: &str) -> PathBuf {
    let full = root.path().join(path);
    fs::create_dir_all(&full).unwrap();
    full
}

fn file_in(root: &TempDir, path: &str) -> PathBuf {
    put(root, path, b"x");
    root.path().join(path)
}

#[test]
fn known_vault_picks_the_longest_nested() {
    let root = TempDir::new().unwrap();
    let outer = dir_in(&root, "a");
    let inner = dir_in(&root, "a/b");
    let file = file_in(&root, "a/b/n.md");
    assert_eq!(
        known_vault(&file, &[outer, inner.clone()], false),
        Some(inner)
    );
}

#[test]
fn known_vault_case_ignores_case_when_asked() {
    let root = TempDir::new().unwrap();
    let vault = dir_in(&root, "Vault");
    let file = file_in(&root, "Vault/n.md");
    let upper = PathBuf::from(vault.to_string_lossy().to_uppercase());
    // Só vale onde o sistema de arquivos também ignora maiúsculas.
    if fs::canonicalize(&upper).is_ok() {
        assert_eq!(
            known_vault(&file, &[upper.clone()], true),
            Some(upper.clone())
        );
    }
}

#[test]
fn known_vault_resolves_dot_dot() {
    let root = TempDir::new().unwrap();
    let vault = dir_in(&root, "v");
    dir_in(&root, "other");
    let file = file_in(&root, "other/n.md");
    let sneaky = root.path().join("other/../v/../other/n.md");
    assert_eq!(known_vault(&sneaky, &[vault.clone()], false), None);
    let inside = file_in(&root, "v/m.md");
    let via = root.path().join("other/../v/m.md");
    assert_eq!(known_vault(&via, &[vault.clone()], false), Some(vault));
    assert!(file.exists() && inside.exists());
}

#[test]
fn known_vault_ignores_missing_recent_and_outsiders() {
    let root = TempDir::new().unwrap();
    let vault = dir_in(&root, "v");
    let file = file_in(&root, "out/n.md");
    let gone = root.path().join("gone");
    assert_eq!(known_vault(&file, &[gone, vault], false), None);
}

#[test]
fn marked_root_finds_scriba_two_levels_up() {
    let root = TempDir::new().unwrap();
    dir_in(&root, "v/.scriba");
    let file = file_in(&root, "v/a/b/n.md");
    let (found, marker) = marked_root(&file).unwrap();
    assert_eq!(marker, Marker::Scriba);
    assert_eq!(found, fs::canonicalize(root.path().join("v")).unwrap());
}

#[test]
fn marked_root_prefers_the_closest_marker() {
    let root = TempDir::new().unwrap();
    dir_in(&root, "v/.scriba");
    dir_in(&root, "v/a/.obsidian");
    let file = file_in(&root, "v/a/b/n.md");
    let (found, marker) = marked_root(&file).unwrap();
    assert_eq!(marker, Marker::Obsidian);
    assert_eq!(found, fs::canonicalize(root.path().join("v/a")).unwrap());
}

#[test]
fn marked_root_prefers_scriba_in_the_same_folder() {
    let root = TempDir::new().unwrap();
    dir_in(&root, "v/.scriba");
    dir_in(&root, "v/.obsidian");
    let file = file_in(&root, "v/n.md");
    assert_eq!(marked_root(&file).unwrap().1, Marker::Scriba);
}

#[test]
fn marked_root_is_none_without_marks() {
    let root = TempDir::new().unwrap();
    let file = file_in(&root, "a/n.md");
    assert_eq!(marked_root(&file), None);
}
