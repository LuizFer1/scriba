//! Índices de links e de busca do vault (D43), montados fora da thread da
//! interface e atualizados aos poucos.
//!
//! O conteúdo indexado é o mesmo que o editor mostra (o arquivo sem o BOM), de
//! modo que as posições dos índices valem para o texto aberto.
//!
//! Gravações do próprio aplicativo entram na hora; o resto vem de comparar o
//! disco com o que se conhece (tamanho e data), só nos caminhos avisados pelo
//! vigia ou, quando ele se perde, no vault inteiro.
//!
//! Na abertura, o que se conhece vem do cache ([`scriba_core::cache`]), e só o
//! que mudou é lido. O cache recebe só o que foi lido do disco: uma nota salva
//! pelo aplicativo é relida na abertura seguinte.

use std::cell::{Ref, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Instant, SystemTime};

use gpui_kit::{Context, SharedString, Task};
use scriba_core::cache::{Cache, Row, Writer, extract_all, parallel_map};
use scriba_core::links::{LinkIndex, LinkKind};
use scriba_core::search::SearchIndex;
use scriba_core::vault::{Vault, VaultPath};

use crate::app;

/// O que basta para saber se um arquivo mudou.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileMeta {
    modified: Option<SystemTime>,
    len: u64,
}

impl FileMeta {
    fn of(metadata: &std::fs::Metadata) -> Self {
        Self {
            modified: metadata.modified().ok(),
            len: metadata.len(),
        }
    }
}

/// Os índices em si.
#[derive(Default)]
pub struct IndexData {
    pub links: LinkIndex,
    pub search: SearchIndex,
    /// Notas e anexos conhecidos.
    files: BTreeMap<VaultPath, FileMeta>,
    /// Texto das notas incorporadas (`![[…]]`), pedido a cada quadro.
    embeds: RefCell<BTreeMap<VaultPath, SharedString>>,
    /// Muda quando um link ou embed pode passar a levar a outra coisa.
    epoch: u64,
}

impl IndexData {
    /// Notas e anexos do vault, em ordem.
    pub fn files(&self) -> impl Iterator<Item = &VaultPath> {
        self.files.keys()
    }

    /// Os arquivos que estão em `path` (ele mesmo ou dentro dele).
    pub fn files_under(&self, path: &VaultPath) -> Vec<VaultPath> {
        let inside = format!("{path}/");
        self.files
            .keys()
            .filter(|file| *file == path || file.as_str().starts_with(&inside))
            .cloned()
            .collect()
    }

    /// Texto de uma nota para incorporar, lido uma vez e guardado.
    pub fn embedded(&self, vault: &Vault, path: &VaultPath) -> Option<SharedString> {
        if let Some(text) = self.embeds.borrow().get(path) {
            return Some(text.clone());
        }
        let text = SharedString::from(vault.read(path).ok()?.content);
        self.embeds.borrow_mut().insert(path.clone(), text.clone());
        Some(text)
    }

    /// Resolve um alvo escrito na nota `from`, como wikilink ou link Markdown.
    pub fn resolve_any(&self, from: &VaultPath, target: &str) -> Option<VaultPath> {
        self.links
            .resolve(from, target, LinkKind::Markdown)
            .or_else(|| self.links.resolve(from, target, LinkKind::Wiki))
    }

    fn put(&mut self, path: &VaultPath, content: Option<&str>, meta: FileMeta) {
        let delta = Delta {
            changed: vec![(path.clone(), content.map(str::to_owned), meta)],
            removed: Vec::new(),
        };
        self.apply(delta, &HashSet::new());
    }

    /// Aplica o que mudou, menos o que está em `skip`. Extrai as notas em
    /// paralelo e resolve os links uma vez só.
    fn apply(&mut self, delta: Delta, skip: &HashSet<VaultPath>) -> bool {
        let mut removed = delta.removed;
        removed.retain(|path| !skip.contains(path));
        let mut notes = Vec::new();
        // Anexos, e notas que não são UTF-8: só o nome interessa.
        let mut others = Vec::new();
        let mut changed = !removed.is_empty();
        for (path, content, meta) in delta.changed {
            if skip.contains(&path) {
                continue;
            }
            changed = true;
            let embedded = self.embeds.borrow_mut().remove(&path).is_some();
            // Um anexo que muda também: a imagem guardada pelo editor ficou
            // velha.
            if embedded || !self.files.contains_key(&path) || !path.is_note() {
                self.epoch += 1;
            }
            self.files.insert(path.clone(), meta);
            match content {
                Some(content) if path.is_note() => notes.push((path, content)),
                _ => others.push(path),
            }
        }
        for path in &removed {
            self.epoch += 1;
            self.search.remove(path);
            self.files.remove(path);
            self.embeds.borrow_mut().remove(path);
        }
        for path in &others {
            self.search.remove(path);
        }
        let extracted = extract_all(&notes).into_iter().zip(&notes);
        let search = &mut self.search;
        let links: Vec<_> = extracted
            .map(|((data, prepared), (path, _))| {
                search.insert(path, prepared);
                (path.clone(), data)
            })
            .collect();
        self.links.update_all(&removed, links, &others);
        changed
    }
}

/// O que gravar no cache de um conjunto de mudanças.
fn rows(delta: &Delta) -> Vec<Row> {
    delta
        .changed
        .iter()
        .map(|(path, content, meta)| Row {
            path: path.clone(),
            modified: meta.modified,
            len: meta.len,
            content: content.clone(),
        })
        .collect()
}

/// A primeira leitura do vault: o que o cache em `file` lembra, conferido contra
/// o disco. O resultado é o mesmo com ou sem cache.
fn first_read(root: &Path, file: Option<PathBuf>) -> (IndexData, Option<Writer>) {
    let mut cache = file.and_then(Cache::open);
    let remembered = cache.as_mut().map(Cache::load).unwrap_or_default();
    let known = remembered
        .iter()
        .map(|row| {
            let meta = FileMeta {
                modified: row.modified,
                len: row.len,
            };
            (row.path.clone(), meta)
        })
        .collect();
    let read_at = SystemTime::now();
    let mut delta = scan(root, &Scope::All, known);
    let writer = cache.map(Cache::into_writer);
    if let Some(writer) = &writer {
        writer.store(rows(&delta), delta.removed.clone(), read_at);
    }
    // Do cache o que não mudou; do disco o resto, já em `delta`.
    let stale: HashSet<VaultPath> = delta
        .changed
        .iter()
        .map(|(path, ..)| path)
        .chain(&delta.removed)
        .cloned()
        .collect();
    delta.removed.clear();
    let unchanged = remembered.into_iter().filter(|r| !stale.contains(&r.path));
    delta.changed.extend(unchanged.map(|row| {
        let meta = FileMeta {
            modified: row.modified,
            len: row.len,
        };
        (row.path, row.content, meta)
    }));
    let mut data = IndexData::default();
    data.apply(delta, &HashSet::new());
    (data, writer)
}

/// O que mudou no disco em relação ao conhecido.
#[derive(Default)]
struct Delta {
    changed: Vec<(VaultPath, Option<String>, FileMeta)>,
    removed: Vec<VaultPath>,
}

/// Onde procurar mudanças.
#[derive(Clone, Debug)]
pub enum Scope {
    All,
    /// Arquivos ou pastas, relativos ao vault.
    Paths(HashSet<VaultPath>),
}

impl Scope {
    fn merge(&mut self, other: Scope) {
        match (self, other) {
            (Scope::All, _) => {}
            (this, Scope::All) => *this = Scope::All,
            (Scope::Paths(mine), Scope::Paths(more)) => mine.extend(more),
        }
    }
}

fn join(root: &Path, path: &VaultPath) -> PathBuf {
    let mut full = root.to_owned();
    full.extend(path.as_str().split('/'));
    full
}

/// Arquivos visíveis dentro de `folder` (`None` é a raiz), como a árvore os vê:
/// sem ocultos nem links simbólicos.
fn walk(dir: &Path, folder: Option<&VaultPath>, out: &mut Vec<(VaultPath, FileMeta)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let (Ok(kind), Ok(path)) = (entry.file_type(), VaultPath::child(folder, &name)) else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            walk(&entry.path(), Some(&path), out);
        } else if let Ok(metadata) = entry.metadata() {
            out.push((path, FileMeta::of(&metadata)));
        }
    }
}

/// Compara o disco com `known`, que traz tudo o que se conhece dentro de
/// `scope`. Roda em qualquer thread.
fn scan(root: &Path, scope: &Scope, known: BTreeMap<VaultPath, FileMeta>) -> Delta {
    let mut found = Vec::new();
    match scope {
        Scope::All => walk(root, None, &mut found),
        Scope::Paths(paths) => {
            for path in paths {
                let full = join(root, path);
                // No Windows o nome antigo de uma troca de maiúsculas ainda
                // abre o arquivo.
                let spelled = std::fs::canonicalize(&full).is_ok_and(|real| {
                    real.file_name().and_then(|n| n.to_str()) == Some(path.name())
                });
                if !spelled {
                    continue;
                }
                match std::fs::symlink_metadata(&full) {
                    Ok(meta) if meta.is_dir() => walk(&full, Some(path), &mut found),
                    Ok(meta) if meta.is_file() => found.push((path.clone(), FileMeta::of(&meta))),
                    _ => {}
                }
            }
        }
    }
    let mut known = known;
    let vault = Vault::open(root).ok();
    found.retain(|(path, meta)| known.remove(path) != Some(*meta));
    let contents = parallel_map(&found, |(path, _)| {
        path.is_note()
            .then(|| vault.as_ref()?.read(path).ok())
            .flatten()
            .map(|note| note.content)
    });
    Delta {
        changed: found
            .into_iter()
            .zip(contents)
            .map(|((path, meta), content)| (path, content, meta))
            .collect(),
        removed: known.into_keys().collect(),
    }
}

/// Os índices do vault aberto. As vistas observam: muda quando algo é
/// indexado.
#[derive(Default)]
pub struct VaultIndex {
    data: Rc<RefCell<IndexData>>,
    root: Option<PathBuf>,
    /// Muda a cada vault aberto: respostas atrasadas são descartadas.
    generation: u64,
    ready: bool,
    running: Option<Task<()>>,
    /// Pedido que chegou com uma varredura em andamento.
    pending: Option<Scope>,
    /// Atualizado pelo aplicativo durante a varredura: o que ela leu é velho.
    touched: HashSet<VaultPath>,
    /// Grava no cache o que as varreduras lerem.
    cache: Option<Writer>,
}

impl VaultIndex {
    /// Os índices, para ler. Não guarde o empréstimo.
    pub fn data(&self) -> Ref<'_, IndexData> {
        self.data.borrow()
    }

    /// Os índices compartilhados, para quem não tem `cx` (resolvedores).
    pub fn shared(&self) -> Rc<RefCell<IndexData>> {
        self.data.clone()
    }

    /// `false` enquanto o vault ainda está sendo lido.
    pub fn is_ready(&self) -> bool {
        self.ready
    }

    /// Muda quando os links e embeds precisam ser resolvidos de novo.
    pub fn epoch(&self) -> u64 {
        self.data.borrow().epoch
    }

    /// Para quem vai reescrever arquivos e não pode esperar: se o vault ainda
    /// está sendo lido, lê tudo agora.
    pub fn ensure_current(&mut self, cx: &mut Context<Self>) {
        if self.ready {
            return;
        }
        let Some(root) = &self.root else { return };
        // Sem cache: a leitura em andamento ainda o está usando.
        let (mut data, _) = first_read(root, None);
        data.epoch += self.data.borrow().epoch;
        *self.data.borrow_mut() = data;
        // A varredura em andamento ficou velha.
        self.generation += 1;
        self.running = None;
        self.pending = None;
        self.ready = true;
        cx.notify();
    }

    /// Começa a indexar o vault em `root`.
    pub fn open(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        self.close(cx);
        self.root = Some(root);
        self.sync(Scope::All, cx);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        self.data = Rc::default();
        self.root = None;
        self.ready = false;
        self.running = None;
        self.pending = None;
        self.touched.clear();
        self.cache = None;
        cx.notify();
    }

    /// Uma gravação do próprio aplicativo: vale na hora.
    pub fn note_saved(&mut self, path: &VaultPath, content: &str, cx: &mut Context<Self>) {
        let Some(root) = &self.root else { return };
        let meta = std::fs::metadata(join(root, path))
            .map(|metadata| FileMeta::of(&metadata))
            .unwrap_or(FileMeta {
                modified: None,
                len: content.len() as u64,
            });
        self.data.borrow_mut().put(path, Some(content), meta);
        self.touched.insert(path.clone());
        cx.notify();
    }

    /// Um arquivo ou pasta passou de `old` para `new`.
    pub fn renamed(&mut self, old: &VaultPath, new: &VaultPath, cx: &mut Context<Self>) {
        // Os índices que estão sendo montados ainda têm o nome antigo.
        if !self.ready {
            self.pending = Some(Scope::All);
        }
        let mut data = self.data.borrow_mut();
        data.epoch += 1;
        let mut moves = Vec::new();
        for from in data.files_under(old) {
            let rest = &from.as_str()[old.as_str().len()..];
            let Ok(to) = VaultPath::new(&format!("{new}{rest}")) else {
                continue;
            };
            if let Some(meta) = data.files.remove(&from) {
                data.files.insert(to.clone(), meta);
            }
            data.search.rename(&from, &to);
            data.embeds.borrow_mut().remove(&from);
            self.touched.insert(from.clone());
            self.touched.insert(to.clone());
            moves.push((from, to));
        }
        data.links
            .rename_all(moves.iter().map(|(from, to)| (from, to)));
        drop(data);
        cx.notify();
    }

    /// Confere o disco em `scope`, em segundo plano.
    pub fn sync(&mut self, scope: Scope, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if self.running.is_some() {
            match &mut self.pending {
                Some(pending) => pending.merge(scope),
                None => self.pending = Some(scope),
            }
            return;
        }
        self.touched.clear();
        let generation = self.generation;
        // A primeira leitura monta os índices inteiros fora da interface.
        let first = !self.ready;
        let cache = app::index_cache_dir(cx).map(|dir| Cache::file_for(&dir, &root));
        let known = {
            let data = self.data.borrow();
            match &scope {
                Scope::All => data.files.clone(),
                Scope::Paths(paths) => paths
                    .iter()
                    .flat_map(|path| data.files_under(path))
                    .filter_map(|file| data.files.get(&file).map(|meta| (file, *meta)))
                    .collect(),
            }
        };
        let work = cx.background_executor().spawn(async move {
            if first {
                let started = Instant::now();
                let (data, writer) = first_read(&root, cache);
                // Para medir a abertura do aplicativo de verdade.
                if std::env::var_os("SCRIBA_TIMINGS").is_some() {
                    let files = data.files.len();
                    let elapsed = started.elapsed().as_millis();
                    eprintln!("scriba: índice pronto: {files} arquivos em {elapsed} ms");
                }
                (Some((data, writer)), Delta::default(), SystemTime::now())
            } else {
                let read_at = SystemTime::now();
                (None, scan(&root, &scope, known), read_at)
            }
        });
        self.running = Some(cx.spawn(async move |this, cx| {
            let (built, delta, read_at) = work.await;
            this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                if let Some(writer) = &this.cache {
                    writer.store(rows(&delta), delta.removed.clone(), read_at);
                }
                this.finish(built, delta, cx);
            })
            .ok();
        }));
        cx.notify();
    }

    fn finish(
        &mut self,
        built: Option<(IndexData, Option<Writer>)>,
        delta: Delta,
        cx: &mut Context<Self>,
    ) {
        self.running = None;
        let changed = match built {
            Some((mut built, writer)) => {
                self.cache = writer;
                // O que o aplicativo gravou enquanto isso é mais novo.
                let newer = self.data.borrow();
                for path in &self.touched {
                    if let Some(meta) = newer.files.get(path)
                        && let Some(root) = &self.root
                        && let Ok(content) = std::fs::read_to_string(join(root, path))
                    {
                        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
                        built.put(path, Some(content), *meta);
                    }
                }
                built.epoch += newer.epoch + 1;
                drop(newer);
                // No lugar: os resolvedores já seguram esta referência.
                *self.data.borrow_mut() = built;
                self.ready = true;
                true
            }
            None => self.data.borrow_mut().apply(delta, &self.touched),
        };
        if let Some(scope) = self.pending.take() {
            self.sync(scope, cx);
        }
        if changed {
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use std::collections::{BTreeMap, HashSet};
    use std::fs::File;
    use std::path::Path;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use scriba_core::vault::VaultPath;

    use super::{IndexData, Scope, first_read, scan};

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
        data.apply(scan(root, &Scope::All, BTreeMap::new()), &HashSet::new());
        assert_eq!(names(data.files()), ["a.md", "p/b.md", "p/foto.png"]);
        assert_eq!(data.search.len(), 2);
        assert_eq!(data.links.backlinks(&path("p/b.md")).len(), 1);
        // Posições no texto sem BOM, com os fins de linha do arquivo.
        assert_eq!(data.links.note(&path("a.md")).unwrap().links[0].range, 4..9);

        let again = scan(root, &Scope::All, data.files.clone());
        assert!(again.changed.is_empty() && again.removed.is_empty());

        std::fs::remove_dir_all(root.join("p")).unwrap();
        std::fs::write(root.join("novo.md"), "x").unwrap();
        let scope = Scope::Paths([path("p"), path("novo.md")].into());
        let known = data
            .files_under(&path("p"))
            .into_iter()
            .filter_map(|file| data.files.get(&file).map(|meta| (file, *meta)))
            .collect();
        data.apply(scan(root, &scope, known), &HashSet::new());
        assert_eq!(names(data.files()), ["a.md", "novo.md"]);
        assert_eq!(data.links.unresolved().len(), 1);
    }

    /// Tudo o que as vistas perguntam aos índices, para comparar duas leituras.
    fn answers(data: &IndexData) -> String {
        let mut out = format!(
            "{:?}\n{:?}\n{:?}\n",
            data.files,
            data.links.graph(),
            data.links.tags()
        );
        for file in data.files() {
            let links = data.links.backlinks(file);
            let from: Vec<_> = links.iter().map(|l| (l.source, &l.link.range)).collect();
            out += &format!("{file}: {from:?} {:?}\n", data.links.note(file));
        }
        for query in ["titulo", "acao", "tag:x", "apelido", "path:p", "e"] {
            out += &format!("{query}: {:?}\n", data.search.search(query, 20));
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
        let (data, writer) = first_read(root, Some(cache.to_owned()));
        writer.expect("um cache").finish();
        data
    }

    fn fresh(root: &Path) -> IndexData {
        first_read(root, None).0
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
    /// `cargo test -p scriba-app --release --lib -- --ignored --nocapture ten_thousand`
    /// Com `SCRIBA_BENCH_VAULT`, o vault gerado fica nessa pasta.
    #[test]
    #[ignore = "gera 10 mil arquivos; rode em release"]
    fn opens_ten_thousand_notes_within_budget() {
        const WORDS: [&str; 12] = [
            "projeto", "reunião", "ideia", "leitura", "casa", "viagem", "código", "revisão",
            "plano", "ação", "memória", "semana",
        ];
        let dir = tempfile::tempdir().unwrap();
        let cached = tempfile::tempdir().unwrap();
        let root = std::env::var_os("SCRIBA_BENCH_VAULT")
            .map_or_else(|| dir.path().to_owned(), Into::into);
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
            data = Some(first_read(&root, Some(cache.clone())).0);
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
            assert!(!data.search.search("reuniao acao memoria", 100).is_empty());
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
        let found = data.search.search("eu", 10);
        let paths: Vec<_> = found.iter().map(|hit| hit.path.to_string()).collect();
        // O antigo veio do cache; o mudado logo antes da leitura foi relido.
        assert_eq!(paths, ["recente.md"]);
    }
}
