use super::rank::{by_name_first, fuzzy_score};
use super::{Entry, Palette, Pick, pickable, ranked};
use crate::settings::PaletteMemory;
use scriba_core::search::match_files;
use scriba_core::vault::VaultPath;

fn folder(path: Option<&str>) -> Entry {
    let path = path.map(|p| VaultPath::new(p).expect("caminho válido"));
    let label = path.as_ref().map_or("Raiz", |p| p.as_str()).to_owned();
    Entry::Folder(path, label.into())
}

#[test]
fn the_folder_list_has_the_root_and_filters_folders() {
    let all = [
        folder(None),
        folder(Some("Projetos")),
        folder(Some("Diário")),
    ];
    assert_eq!(ranked("", &all).len(), 3);
    let found = ranked("proj", &all);
    assert!(matches!(found.as_slice(), [Entry::Folder(Some(p), _)] if p.as_str() == "Projetos"));
    assert!(matches!(
        ranked("raiz", &all).as_slice(),
        [Entry::Folder(None, _)]
    ));
}

fn command(id: &'static str) -> Entry {
    Entry::Command {
        id,
        title: id.into(),
        keys: None,
    }
}

#[test]
fn the_empty_palette_groups_pinned_recent_and_the_rest() {
    let all = [command("a"), command("b"), command("c")];
    let memory = PaletteMemory {
        pinned: vec!["c".into()],
        recent: vec!["b".into()],
        ..Default::default()
    };
    let sections = Palette::grouped(&all, &memory);
    let ids: Vec<Vec<&str>> = sections
        .iter()
        .map(|(_, entries)| {
            entries
                .iter()
                .map(|e| e.command_id().unwrap_or(""))
                .collect()
        })
        .collect();
    assert_eq!(ids, [vec!["c"], vec!["b"], vec!["a"]]);
}

#[test]
fn the_merge_pick_does_not_list_the_current_note() {
    let note = |path| VaultPath::new(path).expect("caminho válido");
    let notes = vec![note("A.md"), note("B.md")];
    let merge = Pick::MergeFrom(note("A.md"));
    assert_eq!(pickable(notes.clone(), &merge), [note("B.md")]);
    assert_eq!(pickable(notes, &Pick::Open).len(), 2);
}

#[test]
fn the_command_search_is_a_subsequence() {
    assert!(fuzzy_score("", "Nova nota").is_some());
    assert!(fuzzy_score("nn", "Nova nota").is_some());
    assert!(fuzzy_score("NOVA NOTA", "nova nota").is_some());
    assert!(fuzzy_score("xyz", "Nova nota").is_none());
    assert!(fuzzy_score("atonavon", "Nova nota").is_none());
}

#[test]
fn word_starts_and_runs_rank_first() {
    let score = |text| fuzzy_score("not", text).unwrap();
    assert!(score("Nota") > score("Anotação"));
    assert!(score("Nota") > score("No outro lado, tudo"));
}

#[test]
fn notes_matched_only_across_the_folder_drop_when_a_name_matches() {
    let note = |path| VaultPath::new(path).expect("caminho válido");
    let files = [
        note("Diário/Relatorio 15-12-2026.md"),
        note("Projetos/Lançamento.md"),
    ];
    let found = by_name_first(match_files("relat", &files, 10));
    let paths: Vec<&str> = found.iter().map(|found| found.path.as_str()).collect();
    assert_eq!(paths, ["Diário/Relatorio 15-12-2026.md"]);
    // Sem nome que case, o caminho ainda serve.
    assert_eq!(by_name_first(match_files("proj/lanc", &files, 10)).len(), 1);
}
