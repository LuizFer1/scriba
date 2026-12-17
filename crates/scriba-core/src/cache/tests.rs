use std::fs;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::Connection;

use super::*;
use crate::links::LinkIndex;
use crate::search::SearchIndex;

/// Os índices montados em lote, como o aplicativo os monta.
fn build(rows: &[Row]) -> (LinkIndex, SearchIndex) {
    let notes: Vec<_> = rows
        .iter()
        .filter_map(|r| Some((r.path.clone(), r.content.clone()?)))
        .collect();
    let others = rows.iter().filter(|r| r.content.is_none()).map(|r| &r.path);
    let mut links = LinkIndex::default();
    let mut search = SearchIndex::default();
    let mut data = Vec::new();
    for ((path, _), (note, doc)) in notes.iter().zip(extract_all(&notes)) {
        search.insert(path, doc);
        data.push((path.clone(), note));
    }
    links.update_all([], data, others);
    (links, search)
}

fn p(path: &str) -> VaultPath {
    VaultPath::new(path).unwrap()
}

/// Uma data bem anterior à leitura, em que se pode confiar.
fn old() -> SystemTime {
    UNIX_EPOCH + Duration::new(1_700_000_000, 123_456_700)
}

fn row(path: &str, content: Option<&str>) -> Row {
    Row {
        path: p(path),
        modified: Some(old()),
        len: content.map_or(3, |c| c.len() as u64),
        content: content.map(str::to_owned),
    }
}

fn sample() -> Vec<Row> {
    vec![
        row(
            "a.md",
            Some("---\naliases: [um]\ntags: [t]\n---\n# Título\n[[b]] #x/y ![[f.png]]\n"),
        ),
        row("b.md", Some("volta para [[um]] e [[Falta]], ação")),
        row("f.png", None),
        row("p/vazia.md", Some("")),
    ]
}

fn sorted(mut rows: Vec<Row>) -> Vec<Row> {
    rows.sort_by(|a, b| a.path.cmp(&b.path));
    rows
}

fn written(file: &std::path::Path, rows: &[Row]) {
    let mut cache = Cache::open(file.to_owned()).unwrap();
    cache.store(rows, &[], SystemTime::now()).unwrap();
}

fn read(file: &std::path::Path) -> Vec<Row> {
    sorted(Cache::open(file.to_owned()).unwrap().load())
}

#[test]
fn keeps_what_was_stored() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("index/c.sqlite");
    written(&file, &sample());
    assert_eq!(read(&file), sorted(sample()));

    let mut cache = Cache::open(file.clone()).unwrap();
    let changed = row("b.md", Some("outra"));
    cache
        .store(
            std::slice::from_ref(&changed),
            &[p("a.md"), p("f.png")],
            SystemTime::now(),
        )
        .unwrap();
    drop(cache);
    assert_eq!(read(&file), [changed, row("p/vazia.md", Some(""))]);
}

#[test]
fn the_writer_applies_batches_in_order() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("c.sqlite");
    let writer = Cache::open(file.clone()).unwrap().into_writer();
    writer.store(sample(), Vec::new(), SystemTime::now());
    writer.store(
        vec![row("b.md", Some("dois"))],
        vec![p("a.md")],
        SystemTime::now(),
    );
    writer.finish();
    let rows = read(&file);
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].content.as_deref(), Some("dois"));
}

#[test]
fn indexes_from_cache_equal_indexes_from_files() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("c.sqlite");
    written(&file, &sample());

    let (links, search) = build(&sample());
    let (cached_links, cached_search) = build(&read(&file));

    // E o mesmo que indexar nota a nota.
    let mut one_by_one = LinkIndex::default();
    let mut found = SearchIndex::default();
    for r in sample() {
        match &r.content {
            Some(content) => {
                one_by_one.update_note(&r.path, content);
                found.update(&r.path, content);
            }
            None => one_by_one.add_file(&r.path),
        }
    }
    for other in [&links, &cached_links] {
        assert_eq!(other.graph(), one_by_one.graph());
        assert_eq!(other.tags(), one_by_one.tags());
        for r in sample() {
            let of = |index: &LinkIndex| {
                let links = index.backlinks(&r.path);
                links
                    .iter()
                    .map(|l| (l.source.clone(), l.link.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(of(other), of(&one_by_one));
            assert_eq!(other.note(&r.path), one_by_one.note(&r.path));
        }
    }
    for query in ["titulo", "acao", "tag:t", "tag:x", "um", "path:p"] {
        assert_eq!(
            search.search(query, 10, |_| true),
            found.search(query, 10, |_| true),
            "{query}"
        );
        assert_eq!(
            cached_search.search(query, 10, |_| true),
            found.search(query, 10, |_| true),
            "{query}"
        );
    }
}

#[test]
fn a_file_changed_right_before_being_read_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("c.sqlite");
    let now = SystemTime::now();
    let mut fresh = row("a.md", Some("a"));
    fresh.modified = Some(now);
    // Também uma data no futuro, de um relógio errado.
    let mut ahead = row("b.md", Some("b"));
    ahead.modified = Some(now + Duration::from_secs(3600));
    let mut cache = Cache::open(file.clone()).unwrap();
    // A leitura no mesmo instante da mudança, para não depender do relógio.
    cache
        .store(&[fresh, ahead, row("c.md", Some("c"))], &[], now)
        .unwrap();
    drop(cache);
    let rows = read(&file);
    assert_eq!(rows[0].modified, None);
    assert_eq!(rows[1].modified, None);
    assert_eq!(rows[2].modified, Some(old()));
}

#[test]
fn a_damaged_row_is_read_again() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("c.sqlite");
    written(&file, &sample());
    let db = Connection::open(&file).unwrap();
    db.execute(
        "UPDATE files SET content = 'estragado' WHERE path = 'b.md'",
        [],
    )
    .unwrap();
    drop(db);
    let rows = read(&file);
    assert_eq!((rows[1].modified, rows[1].content.clone()), (None, None));
    assert_eq!(rows[0], sorted(sample())[0]);
}

#[test]
fn an_unusable_file_is_rebuilt() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("c.sqlite");
    let rebuilt = |what: &str| {
        let mut cache = Cache::open(file.clone()).unwrap();
        assert_eq!(cache.load(), [], "{what}");
        cache.store(&sample(), &[], SystemTime::now()).unwrap();
        drop(cache);
        assert_eq!(read(&file), sorted(sample()), "{what}");
    };

    fs::write(
        &file,
        "isto não é um banco de dados, nem de longe".repeat(20),
    )
    .unwrap();
    rebuilt("lixo");

    let whole = fs::read(&file).unwrap();
    fs::write(&file, &whole[..whole.len() / 2]).unwrap();
    rebuilt("truncado");

    // De uma versão mais nova do aplicativo.
    let db = Connection::open(&file).unwrap();
    db.execute_batch("PRAGMA user_version = 999").unwrap();
    drop(db);
    rebuilt("versão nova");

    // Um banco de outra coisa, com a mesma versão.
    fs::remove_file(&file).unwrap();
    let db = Connection::open(&file).unwrap();
    db.execute_batch("CREATE TABLE files (nome TEXT); PRAGMA user_version = 1")
        .unwrap();
    drop(db);
    rebuilt("outro esquema");

    // Um tipo errado numa linha só aparece na leitura.
    let db = Connection::open(&file).unwrap();
    db.execute("UPDATE files SET len = 'muitos' WHERE path = 'b.md'", [])
        .unwrap();
    drop(db);
    rebuilt("tipo errado");
}

#[test]
fn an_impossible_place_means_no_cache() {
    let dir = tempfile::tempdir().unwrap();
    let blocker = dir.path().join("arquivo");
    fs::write(&blocker, "x").unwrap();
    assert!(Cache::open(blocker.join("c.sqlite")).is_none());
    // Uma pasta onde deveria estar o arquivo.
    let folder = dir.path().join("pasta.sqlite");
    fs::create_dir(&folder).unwrap();
    assert!(Cache::open(folder).is_none());
}

#[test]
fn each_vault_has_its_own_file() {
    let dir = std::path::Path::new("cache");
    let one = Cache::file_for(dir, std::path::Path::new("/notas"));
    assert_eq!(one, Cache::file_for(dir, std::path::Path::new("/notas")));
    assert_ne!(one, Cache::file_for(dir, std::path::Path::new("/outras")));
    assert_eq!(one.parent(), Some(dir));
}

#[test]
fn read_only_open_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    assert!(Cache::open_read_only(&dir.path().join("index/c.sqlite")).is_none());
    assert!(Cache::open_read_only(&dir.path().join("c.sqlite")).is_none());
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn read_only_open_leaves_an_invalid_file_alone() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("c.sqlite");
    fs::write(
        &file,
        b"isto nao e um banco de dados, mas tem bytes de sobra",
    )
    .unwrap();
    let before = fs::read(&file).unwrap();
    assert!(Cache::open_read_only(&file).is_none());
    assert_eq!(fs::read(&file).unwrap(), before);
}

#[test]
fn read_only_open_loads_a_valid_cache() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("c.sqlite");
    written(&file, &sample());
    let mut cache = Cache::open_read_only(&file).unwrap();
    assert_eq!(sorted(cache.load()), sorted(sample()));
}

#[test]
fn a_reader_survives_a_writer_at_work() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("c.sqlite");
    written(&file, &sample());
    let writer = Cache::open(file.clone()).unwrap().into_writer();
    for round in 0..20 {
        writer.store(
            vec![row(&format!("n{round}.md"), Some("x"))],
            vec![],
            SystemTime::now(),
        );
        let mut reader = Cache::open_read_only(&file);
        if let Some(reader) = reader.as_mut() {
            reader.load();
        }
    }
    writer.finish();
    assert!(file.exists());
    assert_eq!(read(&file).len(), sample().len() + 20);
}
