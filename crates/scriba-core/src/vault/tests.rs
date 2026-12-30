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
    assert!(p("x.BASE").has_extension("base"));
    assert!(!p("x.md").has_extension("base") && !p("base").has_extension("base"));
    assert!(p("Ação.Xyz.MD").has_extension("xyz.md"));
    assert_eq!(p("Ação.Xyz.MD").without_extension("xyz.md"), Some("Ação"));
    let known = ["xyz", "xyz.md"];
    assert_eq!(
        p("p/a.b.Xyz.MD").split_name(&known),
        ("a.b", Some("Xyz.MD"))
    );
    assert_eq!(p("a.xyz").split_name(&known), ("a", Some("xyz")));
    assert_eq!(p("a.b.md").split_name(&known), ("a.b", Some("md")));
    assert_eq!(p("a").split_name(&known), ("a", None));
    assert!(!p("xyz.md").has_extension("xyz.md") && !p("axyz.md").has_extension("xyz.md"));
    assert!(!p(".base").has_extension("base") && !p("é").has_extension("x"));
}

#[test]
fn a_path_is_under_itself_and_its_folders() {
    assert!(p("a/b.md").is_under(&p("a")));
    assert!(p("A/b.md").is_under(&p("a")));
    assert!(p("a/b.md").is_under(&p("a/b.md")));
    assert!(!p("ab/c.md").is_under(&p("a")));
}

#[test]
fn a_path_follows_the_folder_that_moved() {
    let moved = |path: &str, old: &str, new: &str| p(path).moved(&p(old), &p(new));
    assert_eq!(moved("a/b.md", "a/b.md", "z.md"), Some(p("z.md")));
    assert_eq!(moved("A/b/c.md", "a", "x/y"), Some(p("x/y/b/c.md")));
    assert_eq!(moved("ab/c.md", "a", "x"), None);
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
fn the_name_order_ignores_accents_and_case() {
    let (dir, vault) = vault();
    for name in ["Rascunho.md", "Índice.md", "casa.md"] {
        put(&dir, name, b"");
    }
    let tree = vault.tree_sorted(TreeSort::Name).unwrap();
    let names: Vec<&str> = tree.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(names, ["casa.md", "Índice.md", "Rascunho.md"]);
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
fn conflict_copies_are_named_after_the_file() {
    let name = conflict_name("Diário", "conflito", "2026-12-09 14.30.05", Some("md"));
    assert_eq!(name, "Diário (conflito 2026-12-09 14.30.05).md");
    assert_eq!(numbered_name(&name, 1), name);
    assert_eq!(
        numbered_name(&name, 2),
        "Diário (conflito 2026-12-09 14.30.05) 2.md"
    );
    assert_eq!(
        numbered_name(&conflict_name("a", "conflict", "t", Some("xyz.md")), 2),
        "a (conflict t) 2.xyz.md"
    );
    assert_eq!(
        numbered_name(&conflict_name("LEIA", "conflict", "t", None), 3),
        "LEIA (conflict t) 3"
    );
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

/// Um link de pasta; no Windows, uma junção, que não pede privilégio.
fn link_folder(target: &Path, link: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link).unwrap();
    #[cfg(windows)]
    {
        let mut command = std::process::Command::new("cmd");
        command.args(["/c", "mklink", "/J"]).arg(link).arg(target);
        assert!(command.output().unwrap().status.success());
    }
}

#[test]
fn the_folder_of_the_app_never_leads_outside() {
    let outside = TempDir::new().unwrap();
    put(&outside, "config.json", br#"{"daily_folder": "de fora"}"#);
    let (dir, _) = vault();
    let month = ".scriba/time/2026-12.md";
    assert_eq!(
        path_inside(dir.path(), month).unwrap(),
        dir.path().join(month)
    );

    link_folder(outside.path(), &dir.path().join(".scriba"));

    assert!(path_inside(dir.path(), ".scriba/config.json").is_err());
    assert!(path_inside(dir.path(), ".scriba/novo.json").is_err());
    assert_eq!(VaultConfig::read(dir.path()), VaultConfig::default());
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
    let found = |name: &str| vault.find_note(name, &["base"]).unwrap();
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

#[test]
fn a_flat_vault_ignores_subfolders() {
    let dir = TempDir::new().unwrap();
    put(&dir, "a.md", b"a");
    put(&dir, "b.md", b"b");
    put(&dir, "sub/c.md", b"c");
    let flat = Vault::open_flat(dir.path()).unwrap();
    let files: Vec<_> = flat
        .files()
        .unwrap()
        .iter()
        .map(|f| f.to_string())
        .collect();
    assert_eq!(files, ["a.md", "b.md"]);
    assert_eq!(flat.tree().unwrap().len(), 2);
    assert_eq!(flat.find_note("c", &["base"]).unwrap(), None);
    assert_eq!(flat.find_note("b", &["base"]).unwrap(), Some(p("b.md")));
    assert!(matches!(
        flat.create_note(&p("sub/d.md"), "d"),
        Err(VaultError::InvalidPath(_))
    ));
    assert!(matches!(
        flat.can_move(&p("a.md"), &p("sub/a.md")),
        Err(VaultError::InvalidPath(_))
    ));
    assert!(flat.create_note(&p("e.md"), "e").is_ok());

    let normal = Vault::open(dir.path()).unwrap();
    assert_eq!(
        normal.find_note("c", &["base"]).unwrap(),
        Some(p("sub/c.md"))
    );
}

#[test]
fn the_real_path_has_no_other_names() {
    let (dir, vault) = vault();
    put(&dir, "Secreta/x.md", b"");
    let real = |path: &str| vault.real_path(&p(path)).unwrap();
    assert_eq!(real("Secreta/x.md"), p("Secreta/x.md"));
    assert_eq!(real("Secreta/Nova/y.md"), p("Secreta/Nova/y.md"));
    if cfg!(windows) {
        for alias in ["secreta/X.MD", "Secreta./x.md", "Secreta /x.md"] {
            assert_eq!(real(alias), p("Secreta/x.md"), "{alias}");
        }
        assert_eq!(real("SECRETA./nova.md"), p("Secreta/nova.md"));
    }
}

#[cfg(unix)]
#[test]
fn the_real_path_follows_links_inside_the_vault() {
    let (dir, vault) = vault();
    put(&dir, "Secreta/x.md", b"");
    std::os::unix::fs::symlink(dir.path().join("Secreta"), dir.path().join("outra")).unwrap();
    let real = vault.real_path(&p("outra/nova.md")).unwrap();
    assert_eq!(real, p("Secreta/nova.md"));
}
