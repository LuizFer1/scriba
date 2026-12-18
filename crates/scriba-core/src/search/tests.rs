use std::time::{Duration, Instant};

use super::*;
use crate::links::LinkIndex;
use crate::vault::Vault;

fn p(path: &str) -> VaultPath {
    VaultPath::new(path).unwrap()
}

fn index(notes: &[(&str, &str)]) -> SearchIndex {
    let mut index = SearchIndex::default();
    for (path, content) in notes {
        index.update(&p(path), content);
    }
    index
}

fn paths(index: &SearchIndex, query: &str) -> Vec<String> {
    index
        .search(query, 50, |_| true)
        .iter()
        .map(|h| h.path.to_string())
        .collect()
}

fn highlighted(hit: &SearchHit) -> Vec<&str> {
    hit.matches
        .iter()
        .map(|r| &hit.snippet[r.clone()])
        .collect()
}

#[test]
fn ignores_case_and_accents_and_reports_original_ranges() {
    let index = index(&[("a.md", "um\r\nÉ a AÇÃO, ação e acao\r\n")]);
    let hits = index.search("acao", 10, |_| true);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].line, 2);
    assert_eq!(hits[0].snippet, "É a AÇÃO, ação e acao");
    assert_eq!(highlighted(&hits[0]), ["AÇÃO", "ação", "acao"]);
    assert_eq!(paths(&index, "AÇÃO"), ["a.md"]);
}

#[test]
fn matches_decomposed_accents() {
    // "ação" com acentos combinantes (NFD).
    let index = index(&[("a.md", "x ac\u{327}a\u{303}o y")]);
    let hits = index.search("ação", 10, |_| true);
    assert_eq!(highlighted(&hits[0]), ["ac\u{327}a\u{303}o"]);
    let hits = index.search("ac", 10, |_| true);
    assert_eq!(highlighted(&hits[0]), ["ac\u{327}"]);
}

#[test]
fn terms_are_and_and_phrases_are_contiguous() {
    let index = index(&[
        ("a.md", "um dois\ntrês"),
        ("b.md", "dois um"),
        ("c.md", "um"),
    ]);
    assert_eq!(paths(&index, "dois um"), ["a.md", "b.md"]);
    assert_eq!(paths(&index, "\"um dois\""), ["a.md"]);
    assert_eq!(paths(&index, "\"um dois"), ["a.md"]);
    assert_eq!(paths(&index, "um tres"), ["a.md"]);
    assert!(paths(&index, "").is_empty());
    assert!(paths(&index, "  \"\" ").is_empty());
    assert!(paths(&index, "quatro").is_empty());
}

#[test]
fn filters_by_tag_and_path() {
    let index = index(&[
        ("Projetos/Casa Nova/a.md", "texto #área/obra"),
        ("b.md", "---\ntags: [area]\n---\ntexto"),
        ("c.md", "texto `#area`"),
    ]);
    assert_eq!(
        paths(&index, "tag:#area texto"),
        ["Projetos/Casa Nova/a.md", "b.md"]
    );
    assert_eq!(paths(&index, "tag:area/obra"), ["Projetos/Casa Nova/a.md"]);
    assert_eq!(
        paths(&index, "path:\"casa nova\" texto"),
        ["Projetos/Casa Nova/a.md"]
    );
    assert_eq!(paths(&index, "path:projetos tag:b"), Vec::<String>::new());
}

#[test]
fn ranks_title_over_heading_over_body() {
    let index = index(&[
        ("a.md", "casa casa casa casa"),
        ("b.md", "# A casa\ntexto"),
        ("Minha casa.md", "nada"),
        ("c.md", "```\n# casa\n```"),
    ]);
    let hits = index.search("casa", 10, |_| true);
    let found: Vec<_> = hits.iter().map(|h| (h.path.as_str(), h.rank)).collect();
    assert_eq!(
        found,
        [
            ("Minha casa.md", MatchRank::Title),
            ("b.md", MatchRank::Heading),
            ("a.md", MatchRank::Body),
            ("c.md", MatchRank::Body),
        ]
    );
    assert_eq!(&"Minha casa"[hits[0].title_matches[0].clone()], "casa");
    assert_eq!((hits[0].line, hits[0].snippet.as_str()), (1, "nada"));
    assert!(hits[0].matches.is_empty());
    assert_eq!((hits[1].line, hits[1].snippet.as_str()), (1, "# A casa"));
    assert_eq!(index.search("casa", 2, |_| true).len(), 2);
}

#[test]
fn picks_the_line_with_most_terms_and_clips_long_lines() {
    let long = format!("{}agulha{}", "é ".repeat(200), " fim".repeat(100));
    let index = index(&[("a.md", &format!("agulha\n{long} palha"))]);
    let hits = index.search("agulha palha", 10, |_| true);
    assert_eq!(hits[0].line, 2);
    assert!(hits[0].clipped_start && hits[0].clipped_end);
    assert!(hits[0].snippet.chars().count() <= 160);
    assert_eq!(highlighted(&hits[0]), ["agulha"]);
}

#[test]
fn follows_updates_removals_and_renames() {
    let mut index = index(&[("a.md", "um")]);
    index.update(&p("a.md"), "dois");
    assert!(paths(&index, "um").is_empty());
    index.rename(&p("a.md"), &p("Novo.md"));
    assert_eq!(paths(&index, "dois novo"), ["Novo.md"]);
    index.remove(&p("Novo.md"));
    assert!(index.is_empty());
}

#[test]
fn fuzzy_matches_subsequences_ignoring_accents() {
    let files: Vec<_> = [
        "Reunião de equipe.md",
        "Receitas/Bolo.md",
        "arquivo/reuniao antiga de janeiro.md",
        "Rua nova.md",
        "img/reunião.png",
    ]
    .iter()
    .map(|f| p(f))
    .collect();
    let found = match_files("reun", &files, 10);
    let names: Vec<_> = found.iter().map(|m| m.path.as_str()).collect();
    assert_eq!(
        names,
        [
            "img/reunião.png",
            "Reunião de equipe.md",
            "arquivo/reuniao antiga de janeiro.md",
        ]
    );
    let best = &found[1];
    let matched: String = best
        .matches
        .iter()
        .map(|r| &best.path.as_str()[r.clone()])
        .collect();
    assert_eq!(matched, "Reun");

    // Iniciais e caminho.
    assert_eq!(
        match_files("rde", &files, 1)[0].path.as_str(),
        "Reunião de equipe.md"
    );
    assert_eq!(
        match_files("rece/bo", &files, 10)[0].path.as_str(),
        "Receitas/Bolo.md"
    );
    assert!(match_files("xyz", &files, 10).is_empty());
    assert_eq!(match_files("", &files, 2).len(), 2);
}

/// Meta D40: busca em 10 mil notas em até 200 ms.
/// `cargo test -p scriba-core --release -- --ignored --nocapture search`
#[test]
#[ignore = "gera 10 mil arquivos; rode em release"]
fn searches_ten_thousand_notes_within_budget() {
    const WORDS: [&str; 12] = [
        "projeto", "reunião", "ideia", "leitura", "casa", "viagem", "código", "revisão", "plano",
        "ação", "memória", "semana",
    ];
    let dir = tempfile::tempdir().unwrap();
    let vault = Vault::open(dir.path()).unwrap();
    for i in 0..10_000 {
        let mut content = format!("---\ntags: [t{}]\n---\n# Nota {i}\n\n", i % 20);
        for line in 0..30 {
            for word in 0..10 {
                content.push_str(WORDS[(i * 7 + line * 3 + word * word) % WORDS.len()]);
                content.push(' ');
            }
            content.push_str(&format!("[[Nota {}]] #geral\n", (i + line) % 10_000));
        }
        if i == 7_777 {
            content.push_str("a palavra agulha aparece só aqui\n");
        }
        let folder = i % 50;
        std::fs::create_dir_all(dir.path().join(format!("p{folder}"))).unwrap();
        std::fs::write(dir.path().join(format!("p{folder}/Nota {i}.md")), content).unwrap();
    }

    let started = Instant::now();
    let files = vault.files().unwrap();
    println!("listagem: {:?}", started.elapsed());

    let started = Instant::now();
    let notes: Vec<_> = files
        .iter()
        .map(|file| (file, vault.read(file).unwrap().content))
        .collect();
    let bytes: usize = notes.iter().map(|(_, content)| content.len()).sum();
    println!(
        "leitura: {} MB em {:?}",
        bytes / 1_000_000,
        started.elapsed()
    );

    let started = Instant::now();
    let mut index = SearchIndex::default();
    for (file, content) in &notes {
        index.update(file, content);
    }
    println!(
        "índice de busca: {} notas em {:?}",
        index.len(),
        started.elapsed()
    );

    let started = Instant::now();
    let mut links = LinkIndex::default();
    for (file, content) in &notes {
        links.update_note(file, content);
    }
    println!("índice de links: {:?}", started.elapsed());

    let target = p("p7/Nota 7.md");
    let started = Instant::now();
    let mentioned = mentioned_notes(&index, &links, &target, |_| true, 200);
    let elapsed = started.elapsed();
    println!("notas citadas: {} em {elapsed:?}", mentioned.0.len());
    #[cfg(not(debug_assertions))]
    assert!(elapsed < Duration::from_millis(200));

    let started = Instant::now();
    let found = links.backlinks(&target).len();
    println!("backlinks: {found} em {:?}", started.elapsed());

    let started = Instant::now();
    let edits = links.rename_edits(&[(target, p("p7/Outra.md"))]).len();
    println!(
        "renomear: {edits} notas editadas em {:?}",
        started.elapsed()
    );

    let started = Instant::now();
    let graph = links.graph();
    println!(
        "grafo: {} arestas em {:?}",
        graph.edges.len(),
        started.elapsed()
    );

    for query in [
        "projeto",
        "agulha",
        "reuniao acao memoria",
        "\"palavra agulha\"",
        "tag:t3 codigo",
        "path:p12 viagem",
        "inexistente",
        "nota",
        "a e",
    ] {
        let started = Instant::now();
        let hits = index.search(query, 100, |_| true);
        let elapsed = started.elapsed();
        println!("{query:?}: {} resultados em {elapsed:?}", hits.len());
        if !cfg!(debug_assertions) {
            assert!(
                elapsed < Duration::from_millis(200),
                "{query:?}: {elapsed:?}"
            );
        }
    }

    let started = Instant::now();
    let found = match_files("nta777", &files, 20);
    println!(
        "quick switcher: {:?} em {:?}",
        found.len(),
        started.elapsed()
    );
}

#[test]
fn search_skips_what_the_filter_rejects_before_the_limit() {
    let index = index(&[
        ("a/um.md", "casa"),
        ("a/dois.md", "casa"),
        ("b/tres.md", "casa"),
    ]);
    let outside_a = |path: &VaultPath| !path.as_str().starts_with("a/");
    let hits = index.search("casa", 1, outside_a);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].path.as_str(), "b/tres.md");
}

#[test]
fn content_returns_indexed_text() {
    let index = index(&[("a.md", "olá mundo")]);
    assert_eq!(index.content(&p("a.md")), Some("olá mundo"));
    assert_eq!(index.content(&p("b.md")), None);
}

fn mentioned(
    source: &str,
    notes: &[(&str, &str)],
    keep: impl Fn(&VaultPath) -> bool,
    limit: usize,
) -> (Vec<(String, Vec<String>)>, bool) {
    let (mut search, mut links) = (SearchIndex::default(), LinkIndex::default());
    for (path, content) in notes {
        search.update(&p(path), content);
        links.update_note(&p(path), content);
    }
    let (found, more) = mentioned_notes(&search, &links, &p(source), keep, limit);
    let found = found
        .into_iter()
        .map(|(path, ms)| (path.to_string(), ms.into_iter().map(|m| m.text).collect()))
        .collect();
    (found, more)
}

fn targets(source: &str, notes: &[(&str, &str)]) -> Vec<String> {
    let (found, _) = mentioned(source, notes, |_| true, 50);
    found.into_iter().map(|f| f.0).collect()
}

#[test]
fn mentioned_notes_find_names_and_aliases() {
    let notes = [
        ("src.md", "falo do Atlas e do mapa"),
        ("Atlas.md", ""),
        ("Outra.md", "---\naliases: [Mapa]\n---\n"),
        ("Nada.md", ""),
    ];
    let (found, more) = mentioned("src.md", &notes, |_| true, 50);
    let expected = |p: &str, m: &str| (p.to_owned(), vec![m.to_owned()]);
    let expected = vec![expected("Atlas.md", "Atlas"), expected("Outra.md", "mapa")];
    assert_eq!((found, more), (expected, false));
}

#[test]
fn mentioned_notes_ignore_case_accents_and_partial_words() {
    let notes = [
        ("src.md", "uma AÇÃO e atlasx"),
        ("Ação.md", ""),
        ("Atlas.md", ""),
    ];
    assert_eq!(targets("src.md", &notes), ["Ação.md"]);
}

#[test]
fn mentioned_notes_skip_code_links_linked_and_self() {
    let body = "`atlas` [[Beta]] [x](Gama.md) src e delta [[Beta|omega]] \n```\nsigma\n```\n";
    let notes = [
        ("src.md", body),
        ("Atlas.md", ""),
        ("Beta.md", ""),
        ("Gama.md", ""),
        ("Delta.md", ""),
        ("Omega.md", ""),
        ("Sigma.md", ""),
    ];
    assert_eq!(targets("src.md", &notes), ["Delta.md"]);
}

#[test]
fn mentioned_notes_respect_keep_and_limit() {
    let notes = [
        ("src.md", "a b c"),
        ("a.md", ""),
        ("b.md", ""),
        ("c.md", ""),
    ];
    let (found, _) = mentioned("src.md", &notes, |p| p.as_str() != "b.md", 50);
    assert_eq!(found.len(), 2);
    let (found, more) = mentioned("src.md", &notes, |_| true, 2);
    assert_eq!((found.len(), more), (2, true));
    let (found, more) = mentioned("src.md", &notes, |_| true, 3);
    assert_eq!((found.len(), more), (3, false));
}

#[test]
fn fold_text_drops_case_and_accents() {
    assert_eq!(fold_text("Fonte de Código"), "fonte de codigo");
}

mod block_query_tests {
    use super::super::block_query;

    #[test]
    fn unclosed_regex_is_kept_as_text() {
        let block = block_query("/usr/bin alfa\nbeta tag:#x");
        assert_eq!(block.query, "/usr/bin alfa beta tag:#x");
        assert!(block.warnings.is_empty());
        assert_eq!(block_query("a / b").query, "a / b");
    }

    #[test]
    fn joins_lines_and_keeps_supported_parts() {
        let block = block_query("alfa\n\"duas palavras\" tag:#x\n-beta");
        assert_eq!(block.query, "alfa \"duas palavras\" tag:#x -beta");
        assert!(block.warnings.is_empty());
    }

    #[test]
    fn warns_and_drops_obsidian_operators() {
        let block = block_query("alfa file:x /re/ FILE:y a OR b");
        assert_eq!(block.query, "alfa a b");
        assert_eq!(block.warnings, ["file:x", "/re/", "FILE:y", "OR"]);
    }

    #[test]
    fn drops_negated_and_quoted_value_operators() {
        let block = block_query("-file:x file:\"a b\" task-todo: match-case:x or");
        assert_eq!(block.query, "or");
        assert_eq!(
            block.warnings,
            ["-file:x", "file:\"a b\"", "task-todo:", "match-case:x"]
        );
    }

    #[test]
    fn regex_with_spaces_is_one_warning() {
        let block = block_query("a /foo bar/ b");
        assert_eq!(block.query, "a b");
        assert_eq!(block.warnings, ["/foo bar/"]);
    }

    #[test]
    fn accented_operator_is_text() {
        assert_eq!(block_query("fíle:x").query, "fíle:x");
    }

    #[test]
    fn quoted_operator_stays_text() {
        let block = block_query("\"file:x\" \"/re/\"");
        assert_eq!(block.query, "\"file:x\" \"/re/\"");
        assert!(block.warnings.is_empty());
    }

    #[test]
    fn empty_block() {
        assert_eq!(block_query("  \n "), Default::default());
    }
}

#[test]
fn clone_is_an_independent_snapshot() {
    let mut original = index(&[("a.md", "alpha")]);
    let snapshot = original.clone();
    original.update(&p("b.md"), "alpha");
    original.update(&p("a.md"), "beta");
    original.rename(&p("a.md"), &p("c.md"));
    assert_eq!(paths(&snapshot, "alpha"), ["a.md"]);
    assert_eq!(snapshot.len(), 1);
}

#[test]
fn search_index_is_send_and_sync() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<SearchIndex>();
}

#[test]
fn query_parts_keep_what_was_written() {
    let parts = query_parts("lançamento tag:Relatorio -path:x path:Estudos \"a b\" -fora");
    assert_eq!(parts.terms, ["lançamento", "\"a b\""]);
    assert_eq!(parts.paths, ["Estudos"]);
    assert_eq!(parts.filters, ["tag:Relatorio", "-path:x", "path:Estudos"]);
    assert_eq!(
        parts.without_paths,
        "lançamento tag:Relatorio -path:x \"a b\" -fora"
    );
    assert_eq!(query_parts("\"tag:x\"").filters, Vec::<&str>::new());
}
