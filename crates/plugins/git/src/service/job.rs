//! Uma sincronização do vault aberto, do clique ao resultado: o que fazer
//! antes, os passos ditos pelo `git` e a releitura do que chegou.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use gpui_kit::component::WindowExt as _;
use gpui_kit::*;
use scriba_shell::app;
use scriba_shell::views::host;
use scriba_shell::workspace::Workspace;
use scriba_shell::workspace::file_kinds::file_kinds;

use super::{Finder, GitService, commit_language, shared};
use crate::warnings::{self, Warning};
use crate::{Choice, Conflict, Identity, Mode, Step, Stop, Synced, questions};

/// O que fazer antes de sincronizar.
pub(crate) enum Job {
    Sync,
    /// Juntar com as respostas dadas aos conflitos.
    Resolve {
        conflicts: Vec<Conflict>,
        choices: Vec<Choice>,
        /// Entra no nome das cópias, como a pergunta disse.
        time: String,
    },
    /// Definir quem assina neste repositório.
    Sign(Identity),
}

impl GitService {
    /// Diz o que parou a sincronização: quem pediu vê a pergunta, e sozinho
    /// nenhuma abre nem o mesmo aviso se repete.
    fn tell(&mut self, mode: Mode, cx: &mut App) {
        let asked = mode != Mode::Automatic;
        let question = asked && self.stop.as_ref().is_some_and(questions::asks);
        if asked || self.stop != self.warned {
            let warning = self.stop.as_ref().and_then(|stop| {
                let waiting = || warnings::waiting(stop).filter(|_| !asked);
                warnings::of(stop, self.unsent.1).or_else(waiting)
            });
            tell_later(warning, cx);
        }
        // Depois do aviso: se a pergunta não abrir, o dela fica.
        if question {
            ask_later(cx);
        }
        // Uma pergunta deixada para depois ainda é avisada uma vez, sozinho.
        self.warned = self.stop.clone().filter(|_| !question);
    }

    pub(super) fn start(
        &mut self,
        vault: PathBuf,
        find: Finder,
        (mode, job): (Mode, Job),
        cx: &mut Context<Self>,
    ) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.running.insert(vault.clone(), cancel.clone());
        // Uma leitura pendente já nasceria velha.
        self.reading = None;
        self.settling = None;
        self.step = Some(Step::Saving);
        self.stop = None;
        self.mode = Some(mode);
        self.retrying = false;
        self.unsent.0 = self.unsent.1;
        self.since = Some(host::now(cx).timestamp());
        let language = commit_language();
        let suffixes = file_kinds(cx).extensions();
        let (say, said) = async_channel::unbounded();
        let root = vault.clone();
        let work = cx.background_spawn(async move {
            let mut git = find(&root)?.git;
            git.language = language;
            git.suffixes = suffixes;
            git.cancel = cancel;
            let mut merged = Synced::default();
            match job {
                Job::Sync => {}
                Job::Sign(identity) => git.set_identity(&identity.name, &identity.email)?,
                Job::Resolve {
                    conflicts,
                    choices,
                    time,
                } => {
                    merged = git.resolve(&conflicts, &choices, mode, &time)?;
                    // Nada dito: a junção já trocou arquivos.
                    let _ = say.try_send(None);
                }
            }
            let mut synced = git.sync(mode, &mut |step| {
                let _ = say.try_send(Some(step));
            })?;
            synced.saved.extend(merged.saved);
            synced.received.extend(merged.received);
            Ok(synced)
        });
        // Solta: desligar o plugin ou trocar de vault não perde o que chegou.
        cx.spawn(async move |this, cx| {
            while let Ok(step) = said.recv().await {
                let _ = this.update(cx, |this, cx| this.stepped(&vault, step, cx));
            }
            let result = work.await;
            let _ = this.update(cx, |this, cx| this.finish(&vault, mode, result, cx));
        })
        .detach();
        cx.notify();
    }

    fn stepped(&mut self, vault: &Path, step: Option<Step>, cx: &mut Context<Self>) {
        // A junção já passou, e o envio pode demorar: uma gravação feita com os
        // valores velhos passaria por cima dos recebidos.
        if matches!(step, None | Some(Step::Sending)) {
            reread(vault, cx);
        }
        let Some(step) = step else {
            return;
        };
        if self.vault.as_deref() == Some(vault) {
            // Voltar a guardar depois de enviar é uma nova tentativa.
            if step == Step::Saving && self.step == Some(Step::Sending) {
                self.retrying = true;
                // Sozinho, só o aviso do fim, que não se repete.
                if self.mode != Some(Mode::Automatic) {
                    tell_later(Some(warnings::advanced()), cx);
                }
            }
            if let Step::Receiving { saved } = step {
                self.unsent.1 = self.unsent.0 + saved;
            }
            self.step = Some(step);
            cx.notify();
        }
    }

    fn finish(
        &mut self,
        vault: &Path,
        mode: Mode,
        result: Result<Synced, Stop>,
        cx: &mut Context<Self>,
    ) {
        self.running.remove(vault);
        // Mesmo parada no envio, a junção pode ter trocado arquivos.
        if !matches!(&result, Ok(synced) if synced.received.is_empty()) {
            reread(vault, cx);
        }
        if self.vault.as_deref() == Some(vault) {
            self.step = None;
            if result.is_ok() {
                self.last = Some(host::now(cx));
                self.unsent = (0, 0);
            }
            self.retrying = false;
            self.stop = result.err();
            self.tell(mode, cx);
            self.refresh(cx);
        }
        cx.notify();
    }
}

/// Faz a janela reler o vault, se ainda é o que está aberto nela.
fn reread(vault: &Path, cx: &mut App) {
    let vault = vault.to_owned();
    cx.defer(move |cx| {
        host::with_workspace(cx, |workspace, window, cx| {
            if workspace.fs(cx).is_some_and(|fs| fs.root() == vault) {
                workspace.vault_received(window, cx);
            }
        });
    });
}

/// Abre a pergunta do que parou; com outro diálogo aberto, deixa só o aviso.
fn ask_later(cx: &mut App) {
    cx.defer(|cx| {
        host::with_workspace(cx, |_, window, cx| {
            if !window.has_active_dialog(cx) {
                return questions::ask(window, cx);
            }
            let waiting = shared(cx).read(cx).stop().and_then(warnings::waiting);
            if waiting.is_some() {
                // Dito como o de uma sincronização sozinha: não se repete, e um
                // sucesso o tira.
                shared(cx).update(cx, |service, _| service.warned = service.stop.clone());
                warnings::show(waiting, window, cx);
            }
        });
    });
}

/// Troca o aviso do Git na janela por `warning`, ou o tira.
pub(super) fn tell_later(warning: Option<Warning>, cx: &mut App) {
    cx.defer(|cx| {
        host::with_workspace(cx, |_, window, cx| warnings::show(warning, window, cx));
    });
}

/// Grava as abas e sincroniza o vault aberto. Com uma sincronização dele em
/// curso, ou sem autorização, não faz nada.
pub fn sync(
    workspace: &mut Workspace,
    mode: Mode,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    run(workspace, mode, Job::Sync, window, cx);
}

/// Como [`sync`], fazendo `job` antes.
pub(crate) fn run(
    workspace: &mut Workspace,
    mode: Mode,
    job: Job,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let service = shared(cx);
    let Some((vault, find)) = service.update(cx, GitService::ready) else {
        return;
    };
    if workspace.fs(cx).is_none_or(|fs| fs.root() != vault) {
        return;
    }
    // Sozinho, não grava o que a pessoa escolheu gravar à mão.
    if mode != Mode::Automatic || app::settings(cx).autosave {
        workspace.save_all(window, cx);
    }
    workspace.store().update(cx, |store, _| store.flush());
    service.update(cx, |service, cx| {
        service.start(vault, find, (mode, job), cx)
    });
}
