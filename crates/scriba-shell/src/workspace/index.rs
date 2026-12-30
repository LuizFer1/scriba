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
use std::collections::HashSet;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Instant, SystemTime};

use gpui_kit::{Context, Task};
use scriba_core::cache::{Cache, Writer};
pub use scriba_core::index::{
    Delta, FileMeta, IndexData, Scope, first_read, join, moves_for, scan,
};
use scriba_core::vault::VaultPath;

use super::panels::VaultMode;
use crate::app;
use crate::views::runtime;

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
    /// Modo avulso: só os arquivos da própria pasta.
    flat: bool,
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
        self.data.borrow().epoch()
    }

    /// Muda a cada alteração do conteúdo indexado.
    pub fn revision(&self) -> u64 {
        self.data.borrow().revision()
    }

    /// Para quem vai reescrever arquivos e não pode esperar: se o vault ainda
    /// está sendo lido, lê tudo agora.
    pub fn ensure_current(&mut self, cx: &mut Context<Self>) {
        if self.ready {
            return;
        }
        let Some(root) = &self.root else { return };
        // Sem cache: a leitura em andamento ainda o está usando.
        let (mut data, _) = first_read(root, None, self.flat);
        data.take_counters_from(&self.data.borrow(), 0);
        *self.data.borrow_mut() = data;
        // A varredura em andamento ficou velha.
        self.generation += 1;
        self.running = None;
        self.pending = None;
        self.ready = true;
        cx.notify();
    }

    /// Começa a indexar o vault em `root`.
    pub fn open(&mut self, root: PathBuf, mode: VaultMode, cx: &mut Context<Self>) {
        self.close(cx);
        self.flat = mode.is_standalone();
        self.root = Some(root);
        self.sync(Scope::All, cx);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        // A contagem segue subindo: um cache por revisão não pode confundir vaults.
        let revision = self.data.borrow().revision() + 1;
        self.data = Rc::new(RefCell::new(IndexData::with_revision(revision)));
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
        let meta = FileMeta::read(root, path, content.len() as u64);
        self.data.borrow_mut().put(path, Some(content), meta);
        self.touched.insert(path.clone());
        cx.notify();
        // Depois de quem gravou terminar: a janela está em uso.
        let path = path.clone();
        cx.defer(move |cx| runtime::saved(&path, cx));
    }

    /// Um arquivo ou pasta passou de `old` para `new`.
    pub fn renamed(&mut self, old: &VaultPath, new: &VaultPath, cx: &mut Context<Self>) {
        // Os índices que estão sendo montados ainda têm o nome antigo.
        if !self.ready {
            self.pending = Some(Scope::All);
        }
        let moves = self.data.borrow_mut().rename_paths(old, new);
        for (from, to) in moves {
            self.touched.insert(from);
            self.touched.insert(to);
        }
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
        let flat = self.flat;
        let cache = app::index_cache_dir(cx).map(|dir| Cache::file_for(&dir, &root));
        let known = self.data.borrow().known_in(&scope);
        let work = cx.background_executor().spawn(async move {
            if first {
                let started = Instant::now();
                let (data, writer) = first_read(&root, cache, flat);
                // Para medir a abertura do aplicativo de verdade.
                if std::env::var_os("SCRIBA_TIMINGS").is_some() {
                    let files = data.files_len();
                    let elapsed = started.elapsed().as_millis();
                    eprintln!("scriba: índice pronto: {files} arquivos em {elapsed} ms");
                }
                (Some((data, writer)), Delta::default(), SystemTime::now())
            } else {
                let read_at = SystemTime::now();
                (None, scan(&root, &scope, known, flat), read_at)
            }
        });
        self.running = Some(cx.spawn(async move |this, cx| {
            let (built, delta, read_at) = work.await;
            this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                if let Some(writer) = &this.cache {
                    delta.store_in(writer, read_at);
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
                    if let Some(meta) = newer.meta(path)
                        && let Some(root) = &self.root
                        && let Ok(content) = std::fs::read_to_string(join(root, path))
                    {
                        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);
                        built.put(path, Some(content), meta);
                    }
                }
                built.take_counters_from(&newer, 1);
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
