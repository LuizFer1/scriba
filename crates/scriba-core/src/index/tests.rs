// Importação explícita: `use super::*` traria o `test` do GPUI.
use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::vault::VaultPath;

use super::{FileMeta, IndexData, Scope, first_read, first_read_readonly, scan};

fn path(path: &str) -> VaultPath {
    VaultPath::new(path).unwrap()
}

fn names<'a>(paths: impl Iterator<Item = &'a VaultPath>) -> Vec<String> {
    paths.map(ToString::to_string).collect()
}

#[test]
fn a_scan_reports_only_what_changed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("p")).unwrap();
    std::fs::create_dir_all(root.join(".obsidian")).unwrap();
    std::fs::write(root.join("a.md"), "\u{feff}# A [[b]]\r\n").unwrap();
    std::fs::write(root.join("p/b.md"), "#tag").unwrap();
    std::fs::write(root.join("p/foto.png"), "x").unwrap();
    std::fs::write(root.join(".obsidian/c.md"), "oculto").unwrap();

    let mut data = IndexData::default();
    data.apply(
        scan(root, &Scope::All, BTreeMap::new(), false),
        &HashSet::new(),
    );
    assert_eq!(names(data.files()), ["a.md", "p/b.md", "p/foto.png"]);
    assert_eq!(data.search.len(), 2);
    assert_eq!(data.links.backlinks(&path("p/b.md")).len(), 1);
    // Posições no texto sem BOM, com os fins de linha do arquivo.
    assert_eq!(data.links.note(&path("a.md")).unwrap().links[0].range, 4..9);

    let again = scan(root, &Scope::All, data.files.clone(), false);
    assert!(again.changed.is_empty() && again.removed.is_empty());

    std::fs::remove_dir_all(root.join("p")).unwrap();
    std::fs::write(root.join("novo.md"), "x").unwrap();
    let scope = Scope::Paths([path("p"), path("novo.md")].into());
    let known = data
        .files_under(&path("p"))
        .into_iter()
        .filter_map(|file| data.files.get(&file).map(|meta| (file, *meta)))
        .collect();
    data.apply(scan(root, &scope, known, false), &HashSet::new());
    assert_eq!(names(data.files()), ["a.md", "novo.md"]);
    assert_eq!(data.links.unresolved().len(), 1);
}

/// Tudo o que as vistas perguntam aos índices, para comparar duas leituras.
fn answers(data: &IndexData) -> String {
    // A criação não vem do cache: só o que decide "mudou".
    let files: Vec<_> = (data.files.iter())
        .map(|(path, meta)| (path, meta.modified, meta.len))
        .collect();
    let mut out = format!(
        "{:?}\n{:?}\n{:?}\n",
        files,
        data.links.graph(),
        data.links.tags()
    );
    for file in data.files() {
        let links = data.links.backlinks(file);
        let from: Vec<_> = links.iter().map(|l| (l.source, &l.link.range)).collect();
        out += &format!("{file}: {from:?} {:?}\n", data.links.note(file));
    }
    for query in ["titulo", "acao", "tag:x", "apelido", "path:p", "e"] {
        out += &format!("{query}: {:?}\n", data.search.search(query, 20, |_| true));
    }
    out
}

fn write(root: &Path, file: &str, content: &[u8], modified: SystemTime) {
    let full = root.join(file);
    std::fs::create_dir_all(full.parent().unwrap()).unwrap();
    std::fs::write(&full, content).unwrap();
    let file = File::options().write(true).open(full).unwrap();
    file.set_modified(modified).unwrap();
}

/// Lê o vault com o cache em `cache` e espera ele ser gravado.
fn open(root: &Path, cache: &Path) -> IndexData {
    let (data, writer) = first_read(root, Some(cache.to_owned()), false);
    writer.expect("um cache").finish();
    data
}

fn fresh(root: &Path) -> IndexData {
    first_read(root, None, false).0
}

fn long_ago() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_700_000_000)
}

#[test]
fn the_cache_does_not_change_what_is_indexed() {
    let dir = tempfile::tempdir().unwrap();
    let cached = tempfile::tempdir().unwrap();
    let (root, cache) = (dir.path(), cached.path().join("index/c.sqlite"));
    let old = long_ago();
    let a = "\u{feff}# Título\r\n[[b]] [[Falta]] ![[foto.png]] [[apelido]]\r\n";
    write(root, "a.md", a.as_bytes(), old);
    let b = "---\naliases: [apelido]\n---\nação #x [[a]]\n";
    write(root, "p/b.md", b.as_bytes(), old);
    write(root, "p/c.md", b"[[b]] primeiro", old);
    write(root, "foto.png", b"x", old);
    write(root, "latin1.md", &[b'a', 0xe7, 0xe3, b'o'], old);

    let expected = answers(&fresh(root));
    assert_eq!(answers(&open(root, &cache)), expected, "sem cache ainda");
    assert_eq!(answers(&open(root, &cache)), expected, "do cache");

    // Mudanças com o aplicativo fechado: alterar, apagar, criar, renomear
    // e voltar um arquivo a uma data antiga.
    write(root, "a.md", b"[[c]] agora", old + Duration::from_secs(60));
    std::fs::remove_file(root.join("foto.png")).unwrap();
    write(root, "novo.md", b"# Novo [[a]] #x", old);
    std::fs::rename(root.join("p/b.md"), root.join("p/d.md")).unwrap();
    write(
        root,
        "p/c.md",
        b"[[d]] segundo!",
        old - Duration::from_secs(60),
    );
    let expected = answers(&fresh(root));
    assert_eq!(answers(&open(root, &cache)), expected, "depois de mudar");
    assert_eq!(answers(&open(root, &cache)), expected, "do cache de novo");

    std::fs::write(&cache, b"lixo".repeat(1000)).unwrap();
    assert_eq!(answers(&open(root, &cache)), expected, "cache estragado");
    assert_eq!(answers(&open(root, &cache)), expected, "cache refeito");
}

/// Metas de D40 no caminho de abertura do aplicativo.
/// `cargo test -p scriba-core --release --lib -- --ignored --nocapture ten_thousand`
/// Com `SCRIBA_BENCH_VAULT`, o vault gerado fica nessa pasta.
#[test]
#[ignore = "gera 10 mil arquivos; rode em release"]
fn opens_ten_thousand_notes_within_budget() {
    const WORDS: [&str; 12] = [
        "projeto", "reunião", "ideia", "leitura", "casa", "viagem", "código", "revisão", "plano",
        "ação", "memória", "semana",
    ];
    let dir = tempfile::tempdir().unwrap();
    let cached = tempfile::tempdir().unwrap();
    let root =
        std::env::var_os("SCRIBA_BENCH_VAULT").map_or_else(|| dir.path().to_owned(), Into::into);
    for i in 0..10_000 {
        let mut content = format!("---\ntags: [t{}]\n---\n# Nota {i}\n\n", i % 20);
        for line in 0..30 {
            for word in 0..10 {
                content.push_str(WORDS[(i * 7 + line * 3 + word * word) % WORDS.len()]);
                content.push(' ');
            }
            content.push_str(&format!("[[Nota {}]] #geral\n", (i + line) % 10_000));
        }
        let file = format!("p{}/Nota {i}.md", i % 50);
        write(&root, &file, content.as_bytes(), long_ago());
    }
    let timed = |label: &str, work: &mut dyn FnMut()| {
        let started = std::time::Instant::now();
        work();
        let elapsed = started.elapsed();
        println!("{label}: {elapsed:?}");
        elapsed
    };

    let cache = cached.path().join("c.sqlite");
    timed("abertura sem cache", &mut || {
        assert_eq!(fresh(&root).files().count(), 10_000);
    });
    timed("primeira abertura, gravando o cache", &mut || {
        open(&root, &cache);
    });
    println!(
        "cache: {} MB",
        std::fs::metadata(&cache).unwrap().len() / 1_000_000
    );
    let mut data = None;
    let warm = timed("abertura com cache", &mut || {
        data = Some(first_read(&root, Some(cache.clone()), false).0);
    });
    let mut data = data.unwrap();

    let target = path("p7/Nota 7.md");
    let moves = vec![(target.clone(), path("p7/Outra.md"))];
    timed("backlinks", &mut || {
        assert_eq!(data.links.backlinks(&target).len(), 29);
    });
    timed("renomear (edições)", &mut || {
        assert_eq!(data.links.rename_edits(&moves).len(), 30);
    });
    timed("grafo", &mut || {
        assert_eq!(data.links.graph().edges.len(), 290_000);
    });
    let search = timed("busca", &mut || {
        assert!(
            !data
                .search
                .search("reuniao acao memoria", 100, |_| true)
                .is_empty()
        );
    });
    timed("salvar uma nota", &mut || {
        let meta = data.files[&target];
        data.put(&target, Some("[[Nota 8]] #geral"), meta);
    });
    if !cfg!(debug_assertions) {
        assert!(warm < Duration::from_secs(2), "{warm:?}");
        assert!(search < Duration::from_millis(200), "{search:?}");
    }
}

#[test]
fn only_a_settled_file_is_taken_from_the_cache() {
    let dir = tempfile::tempdir().unwrap();
    let cached = tempfile::tempdir().unwrap();
    let (root, cache) = (dir.path(), cached.path().join("c.sqlite"));
    // Uma data à frente nunca é de confiança, por mais que a máquina demore
    // até a leitura.
    let recent = SystemTime::now() + Duration::from_secs(3600);
    write(root, "antigo.md", b"um", long_ago());
    write(root, "recente.md", b"um", recent);
    open(root, &cache);

    // Mesmo tamanho e mesma data: só se percebe lendo.
    write(root, "antigo.md", b"eu", long_ago());
    write(root, "recente.md", b"eu", recent);
    let data = open(root, &cache);
    let found = data.search.search("eu", 10, |_| true);
    let paths: Vec<_> = found.iter().map(|hit| hit.path.to_string()).collect();
    // O antigo veio do cache; o mudado logo antes da leitura foi relido.
    assert_eq!(paths, ["recente.md"]);
}

#[test]
fn changing_aliases_bumps_the_epoch() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("a.md"), "---\naliases: [um]\n---\ncorpo").unwrap();
    let mut data = fresh(root);
    let rescan = |data: &mut IndexData| {
        let delta = scan(root, &Scope::All, data.files.clone(), false);
        data.apply(delta, &HashSet::new());
    };

    let before = data.epoch;
    std::fs::write(root.join("a.md"), "---\naliases: [um]\n---\ncorpo maior").unwrap();
    rescan(&mut data);
    assert_eq!(data.epoch, before, "salvar sem mexer nos apelidos");

    std::fs::write(root.join("a.md"), "---\naliases: [dois]\n---\ncorpo maior").unwrap();
    rescan(&mut data);
    assert_eq!(data.epoch, before + 1);
}

#[test]
fn saving_a_different_body_bumps_the_revision_and_not_the_epoch() {
    let mut data = IndexData::default();
    let a = path("a.md");
    let meta = FileMeta {
        modified: None,
        created: None,
        len: 0,
    };
    data.put(&a, Some("corpo"), meta);
    let (epoch, revision) = (data.epoch, data.revision);
    data.put(&a, Some("corpo maior"), meta);
    assert_eq!(data.epoch, epoch);
    assert_eq!(data.revision, revision + 1);
}

#[test]
fn the_creation_time_survives_a_warm_cache() {
    let dir = tempfile::tempdir().unwrap();
    let cached = tempfile::tempdir().unwrap();
    let (root, cache) = (dir.path(), cached.path().join("index/c.sqlite"));
    write(root, "a.md", b"# a", long_ago());
    open(root, &cache);
    let warm = open(root, &cache);
    assert!(warm.files.values().all(|meta| meta.created.is_some()));
}

#[test]
fn the_read_only_first_read_matches_the_normal_one() {
    let dir = tempfile::tempdir().unwrap();
    let cached = tempfile::tempdir().unwrap();
    let (root, cache) = (dir.path(), cached.path().join("c.sqlite"));
    write(root, "a.md", b"# A [[b]] #x", long_ago());
    write(root, "b.md", b"[[a]] texto", long_ago());
    let expected = answers(&open(root, &cache));
    let bytes = std::fs::read(&cache).unwrap();
    let data = first_read_readonly(root, crate::cache::Cache::open_read_only(&cache), false);
    assert_eq!(answers(&data), expected);
    assert_eq!(std::fs::read(&cache).unwrap(), bytes);
    assert_eq!(answers(&first_read_readonly(root, None, false)), expected);
}

mod refactor {
    use std::collections::{BTreeMap, HashSet};

    use crate::index::{IndexData, Scope, move_with_links, scan};
    use crate::vault::{Vault, VaultError, VaultPath};

    fn setup(files: &[(&str, &str)]) -> (tempfile::TempDir, Vault, IndexData) {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let full = dir.path().join(name);
            std::fs::create_dir_all(full.parent().unwrap()).unwrap();
            std::fs::write(full, text).unwrap();
        }
        let mut data = IndexData::default();
        let delta = scan(dir.path(), &Scope::All, BTreeMap::new(), false);
        data.apply(delta, &HashSet::new());
        let vault = Vault::open(dir.path()).unwrap();
        (dir, vault, data)
    }

    fn read(dir: &tempfile::TempDir, name: &str) -> String {
        std::fs::read_to_string(dir.path().join(name)).unwrap()
    }

    fn p(path: &str) -> VaultPath {
        VaultPath::new(path).unwrap()
    }

    #[test]
    fn renaming_a_note_rewrites_links_in_the_others() {
        let (dir, vault, mut data) = setup(&[
            ("a.md", "[[b]] e [[b|apelido]] e [x](b.md)"),
            ("b.md", "texto"),
        ]);
        let report = move_with_links(&vault, &mut data, &p("b.md"), &p("c.md")).unwrap();
        assert_eq!(report.moved, p("c.md"));
        assert_eq!((report.links, report.notes), (3, 1));
        assert!(report.failed.is_empty());
        assert_eq!(read(&dir, "a.md"), "[[c]] e [[c|apelido]] e [x](c.md)");
        assert_eq!(data.links.backlinks(&p("c.md")).len(), 3);
    }

    #[test]
    fn moving_a_folder_takes_files_and_links() {
        let (dir, vault, mut data) =
            setup(&[("a.md", "[[pasta/b]] [x](pasta/b.md)"), ("pasta/b.md", "x")]);
        let report = move_with_links(&vault, &mut data, &p("pasta"), &p("outra")).unwrap();
        assert_eq!(read(&dir, "a.md"), "[[outra/b]] [x](outra/b.md)");
        assert_eq!((report.links, report.notes), (2, 1));
        assert!(!data.links.backlinks(&p("outra/b.md")).is_empty());
        assert_eq!(report.moved, p("outra"));
        assert_eq!(read(&dir, "outra/b.md"), "x");
        assert!(!dir.path().join("pasta").exists());
        assert!(data.files().any(|f| f.as_str() == "outra/b.md"));
        assert_eq!(report.failed.len(), 0);
    }

    #[test]
    fn an_existing_destination_is_refused_and_nothing_changes() {
        let (dir, vault, mut data) = setup(&[("a.md", "[[b]]"), ("b.md", "1"), ("c.md", "2")]);
        for target in ["c.md", "C.md"] {
            let result = move_with_links(&vault, &mut data, &p("b.md"), &p(target));
            assert!(matches!(result, Err(VaultError::AlreadyExists(_))));
        }
        assert_eq!(read(&dir, "a.md"), "[[b]]");
        assert_eq!(read(&dir, "b.md"), "1");
    }

    #[test]
    fn a_note_changed_on_disk_goes_to_failed() {
        let (dir, vault, mut data) = setup(&[("a.md", "[[b]]"), ("d.md", "[[b]]"), ("b.md", "x")]);
        std::fs::write(dir.path().join("a.md"), "mudou muito [[b]] aqui").unwrap();
        let report = move_with_links(&vault, &mut data, &p("b.md"), &p("c.md")).unwrap();
        assert_eq!(report.failed, [p("a.md")]);
        assert_eq!((report.links, report.notes), (1, 1));
        assert_eq!(read(&dir, "d.md"), "[[c]]");
    }
}

#[test]
fn a_flat_index_skips_subfolders() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("a.md"), "[[b]]").unwrap();
    std::fs::write(root.join("b.md"), "b").unwrap();
    std::fs::write(root.join("sub/c.md"), "c").unwrap();

    let (data, _) = first_read(root, None, true);
    assert_eq!(names(data.files()), ["a.md", "b.md"]);
    assert_eq!(data.links.backlinks(&path("b.md")).len(), 1);

    let scope = Scope::Paths(HashSet::from([path("sub/c.md"), path("sub")]));
    let delta = scan(root, &scope, BTreeMap::new(), true);
    let mut flat = IndexData::default();
    flat.apply(delta, &HashSet::new());
    assert_eq!(flat.files().count(), 0);

    let normal = first_read(root, None, false).0;
    assert_eq!(names(normal.files()), ["a.md", "b.md", "sub/c.md"]);
}
