use super::super::rename;
use super::*;

/// Gerador pseudoaleatório com semente, para um caso que falha poder ser
/// repetido.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % limit as u64) as usize
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[self.below(items.len())]
    }
}

/// Poucos nomes, repetidos em pastas diferentes: só com colisões um nome novo
/// muda o destino de um link que já existia.
const FOLDERS: [&str; 4] = ["", "a/", "b/", "a/n/"];
const STEMS: [&str; 6] = ["n", "M", "x y", "k", "Σς", "a"];
const ATTACHMENTS: [&str; 3] = ["f.png", "n.pdf", "n"];
const LINKS: [&str; 27] = [
    "[[n]]",
    "[[N]]",
    "[[m]]",
    "[[a/n]]",
    "[[n/n]]",
    "[[/b/n]]",
    "[[./n]]",
    "[[../n]]",
    "[[a/../m]]",
    "[[n.md]]",
    "[[k]]",
    "[[um]]",
    "[[Dois|d]]",
    "[[x y#t]]",
    "[x](x%20y.md)",
    "[n](n.md)",
    "[n](../a/n.md)",
    "[n](n/m.md)",
    "[[./a/]]",
    "[[../a/]]",
    "[[b/.]]",
    "[[..]]",
    "[[#aqui]]",
    "![[f.png]]",
    "[[n.pdf]]",
    "[[σς]]",
    "[[.\\m]]",
];
const ALIASES: [&str; 5] = ["um", "dois", "n", "a/n", "M"];

fn random_note(random: &mut Random) -> String {
    let mut text = String::new();
    if random.below(3) == 0 {
        let first = random.pick(&ALIASES);
        let second = random.pick(&ALIASES);
        text = format!("---\naliases: [{first}, {second}]\n---\n");
    }
    for _ in 0..random.below(5) {
        text.push_str(random.pick(&LINKS));
        text.push('\n');
    }
    text
}

fn random_note_path(random: &mut Random) -> VaultPath {
    let folder = random.pick(&FOLDERS);
    p(&format!("{folder}{}.md", random.pick(&STEMS)))
}

/// O vault: o texto de cada nota; `None` para um anexo.
type Model = BTreeMap<VaultPath, Option<String>>;

fn rebuild(model: &Model) -> LinkIndex {
    let mut index = LinkIndex::default();
    for (path, content) in model {
        match content {
            Some(content) => index.update_note(path, content),
            None => index.add_file(path),
        }
    }
    index
}

/// As consultas como eram antes do índice reverso: resolvendo tudo na hora.
fn scan_links(index: &LinkIndex) -> impl Iterator<Item = (&VaultPath, &Link, Option<VaultPath>)> {
    index.notes.iter().flat_map(move |(source, entry)| {
        entry.data.links.iter().map(move |link| {
            let found = index.names.resolve(source, &link.target, link.kind);
            (source, link, found)
        })
    })
}

fn pairs<'a>(links: &[LinkRef<'a>]) -> Vec<(&'a VaultPath, &'a Link)> {
    links.iter().map(|r| (r.source, r.link)).collect()
}

fn check(index: &LinkIndex, model: &Model, random: &mut Random, context: &str) {
    let fresh = rebuild(model);
    assert!(index.notes == fresh.notes, "notas e destinos: {context}");
    assert!(index.reverse == fresh.reverse, "índice reverso: {context}");

    for (source, entry) in &index.notes {
        let resolved: Vec<_> = entry
            .data
            .links
            .iter()
            .map(|link| index.names.resolve(source, &link.target, link.kind))
            .collect();
        assert_eq!(entry.targets, resolved, "{source}: {context}");
    }
    for path in model.keys() {
        let expected: Vec<_> = scan_links(index)
            .filter(|(source, _, found)| *source != path && found.as_ref() == Some(path))
            .map(|(source, link, _)| (source, link))
            .collect();
        assert_eq!(
            pairs(&index.backlinks(path)),
            expected,
            "backlinks de {path}: {context}"
        );
    }
    let expected: Vec<_> = scan_links(index)
        .filter(|(.., found)| found.is_none())
        .map(|(source, link, _)| (source, link))
        .collect();
    assert_eq!(pairs(&index.unresolved()), expected, "{context}");
    assert_eq!(index.graph(), fresh.graph(), "{context}");

    // Uma movimentação qualquer: as notas candidatas têm de bastar.
    let paths: Vec<_> = model.keys().cloned().collect();
    if paths.is_empty() {
        return;
    }
    let old = paths[random.below(paths.len())].clone();
    let new = if old.is_note() {
        random_note_path(random)
    } else {
        p(&format!("{}{}", random.pick(&FOLDERS), old.name()))
    };
    if model.contains_key(&new) {
        return;
    }
    let moves = vec![(old, new)];
    let moved = moves.iter().map(|(a, b)| (a, b)).collect();
    let names = rename::names_after(&index.names, &index.notes, &moves);
    let expected: Vec<_> = index
        .notes
        .iter()
        .filter_map(|(source, entry)| rename::edits_for(source, entry, &moved, &names))
        .collect();
    assert_eq!(
        index.rename_edits(&moves),
        expected,
        "renomear {moves:?}: {context}"
    );
}

/// Atualizar, remover, renomear e anexar em ordem qualquer tem de dar o mesmo
/// índice que montar tudo de novo.
#[test]
fn incremental_updates_equal_a_rebuild() {
    for seed in 1..=120u64 {
        let mut random = Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut index = LinkIndex::default();
        let mut model = Model::new();
        for step in 0..40 {
            let existing: Vec<_> = model.keys().cloned().collect();
            let any =
                (!existing.is_empty()).then(|| existing[random.below(existing.len())].clone());
            let operation = random.below(10);
            match (operation, any) {
                (0..=3, _) => {
                    let path = random_note_path(&mut random);
                    let content = random_note(&mut random);
                    index.update_note(&path, &content);
                    model.insert(path, Some(content));
                }
                (4, _) => {
                    let folder = random.pick(&FOLDERS);
                    let path = p(&format!("{folder}{}", random.pick(&ATTACHMENTS)));
                    index.add_file(&path);
                    model.entry(path).or_insert(None);
                }
                (5, Some(path)) => {
                    index.remove(&path);
                    model.remove(&path);
                }
                (6, Some(old)) => {
                    // Uma nota que deixa de ser UTF-8 vira só um nome.
                    index.remove(&old);
                    index.add_file(&old);
                    model.insert(old, None);
                }
                (7, Some(old)) => {
                    let new = if old.is_note() {
                        random_note_path(&mut random)
                    } else {
                        p(&format!("{}{}", random.pick(&FOLDERS), old.name()))
                    };
                    // Trocar só as maiúsculas também é renomear.
                    if !model.contains_key(&new) {
                        index.rename(&old, &new);
                        let content = model.remove(&old).unwrap();
                        model.insert(new, content);
                    }
                }
                (8, Some(_)) => {
                    // Uma pasta inteira, de uma vez.
                    let moves: Vec<_> = existing
                        .iter()
                        .filter_map(|old| {
                            let rest = old.as_str().strip_prefix("a/")?;
                            Some((old.clone(), p(&format!("c/{rest}"))))
                        })
                        .filter(|(_, new)| !model.contains_key(new))
                        .collect();
                    index.rename_all(moves.iter().map(|(a, b)| (a, b)));
                    for (old, new) in moves {
                        let content = model.remove(&old).unwrap();
                        model.insert(new, content);
                    }
                }
                (_, _) => {
                    // Carga em lote por cima do que já existe.
                    let batch: Vec<_> = (0..3)
                        .map(|_| (random_note_path(&mut random), random_note(&mut random)))
                        .collect::<BTreeMap<_, _>>()
                        .into_iter()
                        .collect();
                    let notes = batch
                        .iter()
                        .map(|(path, text)| (path.clone(), extract(text)));
                    // Na mesma leva, um arquivo some e outro vira só um nome.
                    let batched: BTreeSet<_> = batch.iter().map(|(path, _)| path).collect();
                    let mut others = existing.iter().filter(|path| !batched.contains(path));
                    let (gone, binary) = (others.next(), others.next());
                    index.update_all(gone, notes, binary);
                    if let Some(gone) = gone {
                        model.remove(gone);
                    }
                    if let Some(binary) = binary {
                        model.insert(binary.clone(), None);
                    }
                    model.extend(batch.into_iter().map(|(path, text)| (path, Some(text))));
                }
            }
            let context = format!("semente {seed}, passo {step}, operação {operation}");
            check(&index, &model, &mut random, &context);
        }
    }
}
