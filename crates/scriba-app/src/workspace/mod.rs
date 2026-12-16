//! A janela do Scriba: um vault, as abas em painéis e as barras laterais.

mod api;
mod attachments;
mod block_complete;
pub mod daily;
mod dialogs;
pub mod document;
mod file_tree;
pub mod fs;
pub mod history;
mod hover_preview;
pub mod index;
pub mod inline_title;
mod link_target;
pub mod linking;
mod moving;
mod navigation;
pub mod note_view;
mod palette;
mod pane_header;
pub mod panels;
pub mod panes;
mod refactor;
mod render;
mod saving;
mod session;
mod status_bar;
pub mod store;
mod tab_menu;
pub(crate) mod tabs;
mod views;
pub(crate) use hover_preview::PreviewAt;
pub(crate) use views::with_preview;
pub mod watcher;
mod welcome;

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::vault::{TreeSort, VaultPath};

use crate::app::{self, AppState, Launch};
use crate::commands::shell::{self, RunCommand};
use crate::i18n::{t, tf};
use crate::update;
use fs::{FsError, VaultFs};
use index::{Scope, VaultIndex};
use panels::{PanelContext, Placement, VaultModel, ViewRegistry, ViewSpec, register_view};
use panes::Panes;
use store::VaultStore;
use tabs::Tab;

/// As vistas que o próprio aplicativo registra além das configurações.
pub fn register_views(cx: &mut App) {
    register_view(
        cx,
        ViewSpec {
            id: "files",
            title_key: "view.files",
            icon: IconName::Files,
            placement: Placement::Left,
            rail: false,
            build: |context, window, cx| {
                cx.new(|cx| file_tree::FileTree::new(context, window, cx))
                    .into()
            },
        },
    );
    views::register(cx);
}

pub struct Workspace {
    vault: Entity<VaultModel>,
    index: Entity<VaultIndex>,
    resolver_epoch: u64,
    /// Os `^id` que as sugestões de bloco abertas gravariam.
    block_requests: block_complete::BlockRequests,
    preview: hover_preview::HoverPreview,
    tree_sort: TreeSort,
    store: Entity<VaultStore>,
    focus: FocusHandle,
    panes: Panes<Tab>,
    next_tab: u64,
    /// Modo das próximas notas abertas.
    left_open: bool,
    right_open: bool,
    left_view: &'static str,
    right_view: Option<&'static str>,
    /// Vistas registradas já construídas nesta janela.
    views: HashMap<&'static str, AnyView>,
    /// O foco que cada vista tomou ao ser construída, devolvido quando a sua
    /// aba volta a ser a ativa.
    view_focus: HashMap<&'static str, FocusHandle>,
    watch: Option<watcher::Handle>,
    bounds_task: Option<Task<()>>,
    /// Vira a data dos prazos vencidos à meia-noite.
    _midnight: Task<()>,
    _subscriptions: Vec<Subscription>,
}

/// O motivo de uma falha, no idioma em uso.
pub(crate) fn cause(error: FsError) -> SharedString {
    t(match error {
        FsError::NameEmpty => "error.name_empty",
        FsError::NameInvalid => "error.name_invalid",
        FsError::Exists => "error.exists",
        FsError::Conflict => "error.cause.conflict",
        FsError::NotFound => "error.cause.not_found",
        FsError::NotUtf8 => "error.cause.not_utf8",
        FsError::Io => "error.cause.io",
    })
}

impl Workspace {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let vault = cx.new(|_| VaultModel::default());
        let index = cx.new(|_| VaultIndex::default());
        let store = cx.new(|_| VaultStore::default());
        let focus = cx.focus_handle();
        focus.focus(window, cx);

        let this = cx.weak_entity();
        window.on_window_should_close(cx, move |window, cx| {
            this.update(cx, |this, cx| this.request_window_close(window, cx))
                .unwrap_or(true)
        });

        let subscriptions = vec![
            cx.observe(&index, |this, index, cx| {
                let epoch = index.read(cx).epoch();
                if epoch != this.resolver_epoch {
                    this.resolver_epoch = epoch;
                    this.refresh_resolvers(cx);
                }
                cx.notify();
            }),
            cx.observe(&store, |this, store, cx| {
                let sort = store.read(cx).config().tree_sort;
                if sort != this.tree_sort {
                    this.tree_sort = sort;
                    this.refresh_tree(cx);
                }
            }),
            cx.observe_global_in::<AppState>(window, |this, window, cx| {
                this.settings_changed(window, cx)
            }),
            cx.observe_window_appearance(window, |_, window, cx| {
                app::apply_appearance(Some(window), cx)
            }),
            cx.observe_window_bounds(window, |this, window, cx| this.remember_bounds(window, cx)),
            // Uma vista que sai da tela com o foco (a busca, um campo) deixaria
            // a janela sem contexto de teclado, e os atalhos mudos.
            cx.on_focus_lost(window, |this, window, cx| this.focus_active(window, cx)),
            // Depois de o computador dormir, o temporizador pode se atrasar.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() {
                    this.refresh_today(cx);
                }
            }),
            cx.on_app_quit(|this, cx| {
                this.flush_on_quit(cx);
                this.store.update(cx, |store, _| store.flush());
                async {}
            }),
        ];

        Self {
            vault,
            index,
            resolver_epoch: 0,
            block_requests: Default::default(),
            preview: Default::default(),
            tree_sort: TreeSort::default(),
            store,
            focus,
            panes: Panes::default(),
            next_tab: 0,
            left_open: true,
            right_open: false,
            left_view: "files",
            right_view: None,
            views: HashMap::new(),
            view_focus: HashMap::new(),
            watch: None,
            bounds_task: None,
            _midnight: cx.spawn(async move |this, cx| {
                loop {
                    let wait = daily::until_tomorrow(&jiff::Zoned::now());
                    cx.background_executor().timer(wait).await;
                    if this.update(cx, |this, cx| this.refresh_today(cx)).is_err() {
                        break;
                    }
                }
            }),
            _subscriptions: subscriptions,
        }
    }

    /// A janela inicial: o caminho pedido, o último vault ou a primeira execução.
    pub fn launch(launch: Launch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        app::apply_appearance(Some(window), cx);
        let this = Self::new(window, cx);
        // Depois que a janela existir: um erro precisa dela para ser mostrado.
        cx.defer_in(window, move |this, window, cx| {
            if let Some(path) = launch.path {
                this.open_external(&path, window, cx);
            }
            if this.fs(cx).is_none()
                && let Some(last) = app::settings(cx).last_vault.clone()
                && last.is_dir()
            {
                this.open_vault(&last, false, window, cx);
            }
        });
        this
    }

    /// A vista mostrada na barra lateral esquerda.
    pub fn left_view(&self) -> &'static str {
        self.left_view
    }

    pub fn vault(&self) -> &Entity<VaultModel> {
        &self.vault
    }

    pub fn index(&self) -> &Entity<VaultIndex> {
        &self.index
    }

    pub fn store(&self) -> &Entity<VaultStore> {
        &self.store
    }

    fn fs(&self, cx: &App) -> Option<VaultFs> {
        self.vault.read(cx).fs.clone()
    }

    fn toast_error(&self, message: SharedString, window: &mut Window, cx: &mut App) {
        window.push_notification(Notification::error(message).title(t("error.title")), cx);
    }

    fn report(&self, error: FsError, window: &mut Window, cx: &mut App) {
        let message = match error {
            FsError::NameEmpty | FsError::NameInvalid | FsError::Exists => cause(error),
            error => tf("error.io", &[("error", &cause(error))]),
        };
        self.toast_error(message, window, cx);
    }

    // ----- Vault -----

    /// Abre um arquivo ou pasta vindo de fora (linha de comando ou outra
    /// instância). Um arquivo fora do vault atual abre sua pasta, avulsa.
    pub fn open_external(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Ok(path) = std::path::absolute(path) else {
            return;
        };
        if path.is_dir() {
            self.switch_vault(path, false, None, window, cx);
            return;
        }
        if !path.is_file() {
            let message = tf("error.path", &[("path", &path.display().to_string())]);
            self.toast_error(message, window, cx);
            return;
        }
        // O caminho canônico do vault é o que vale para comparar.
        if let Some(fs) = self.fs(cx)
            && let Some(note) = fs.relative(&path)
            && note.is_note()
        {
            self.open_note(&note, false, window, cx);
            return;
        }
        let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else {
            return;
        };
        let note = VaultPath::new(&name.to_string_lossy())
            .ok()
            .filter(VaultPath::is_note);
        self.switch_vault(parent.to_owned(), true, note, window, cx);
    }

    /// Troca de vault depois de resolver o que não foi gravado.
    pub fn switch_vault(
        &mut self,
        root: PathBuf,
        adhoc: bool,
        then_open: Option<VaultPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ids = self.tab_ids();
        self.with_saved(
            ids,
            window,
            cx,
            Box::new(move |this, window, cx| {
                if this.open_vault(&root, adhoc, window, cx)
                    && let Some(note) = then_open
                {
                    this.open_note(&note, false, window, cx);
                }
            }),
        );
    }

    /// Fecha o que está aberto (já gravado) e abre `root`.
    fn open_vault(
        &mut self,
        root: &Path,
        adhoc: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // A ordem da árvore vem da configuração do vault; o store só abre depois da listagem.
        let sort = store::saved_tree_sort(root);
        let Some((fs, tree)) = VaultFs::open(root)
            .and_then(|fs| fs.tree(sort).map(|tree| (fs, tree)))
            .ok()
        else {
            let message = tf("error.vault", &[("path", &root.display().to_string())]);
            self.toast_error(message, window, cx);
            return false;
        };
        self.store
            .update(cx, |store, cx| store.open(fs.root(), !adhoc, cx));
        self.tree_sort = sort;
        self.panes.clear();
        let root = fs.root().to_owned();
        self.watch = watcher::Handle::start(&root, window, cx);
        self.index
            .update(cx, |index, cx| index.open(root.clone(), cx));

        let session = self.session_for(&root, adhoc, cx);
        let expanded = session
            .expanded
            .iter()
            .filter_map(|path| VaultPath::new(path).ok())
            .collect();
        self.vault.update(cx, |vault, cx| {
            *vault = VaultModel {
                fs: Some(fs),
                tree,
                active: None,
                expanded,
                adhoc,
            };
            cx.notify();
        });
        self.restore_tabs(&session, window, cx);
        if !adhoc {
            app::update_settings(cx, |settings| {
                settings.remember_vault(&root);
                settings.last_vault = Some(root.clone());
            });
        }
        self.after_tab_change(window, cx);
        true
    }

    pub fn close_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fs(cx).is_none() {
            return;
        }
        let ids = self.tab_ids();
        self.with_saved(
            ids,
            window,
            cx,
            Box::new(|this, window, cx| {
                this.watch = None;
                this.index.update(cx, |index, cx| index.close(cx));
                // As abas são guardadas antes de fechar.
                this.remember_session(cx);
                this.store.update(cx, |store, cx| store.close(cx));
                this.panes.clear();
                this.vault.update(cx, |vault, cx| {
                    *vault = VaultModel::default();
                    cx.notify();
                });
                app::update_settings(cx, |settings| settings.last_vault = None);
                this.after_tab_change(window, cx);
            }),
        );
    }

    pub fn pick_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(t("welcome.pick_prompt")),
        });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = paths.await
                && let Some(root) = paths.into_iter().next()
            {
                this.update_in(cx, |this, window, cx| {
                    this.switch_vault(root, false, None, window, cx)
                })
                .ok();
            }
        })
        .detach();
    }

    /// Relê a árvore, confere as notas abertas e atualiza os índices.
    pub fn refresh_from_disk(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.disk_changed(Scope::All, window, cx);
    }

    /// O vigia chama isto a cada mudança no vault.
    pub(crate) fn disk_changed(
        &mut self,
        scope: Scope,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.index.update(cx, |index, cx| index.sync(scope, cx));
        self.refresh_tree(cx);
        for id in self.tab_ids() {
            self.check_disk(id, window, cx);
        }
    }

    pub(crate) fn refresh_tree(&mut self, cx: &mut Context<Self>) {
        let Some(fs) = self.fs(cx) else { return };
        // Uma falha passageira mantém a árvore que já se mostrava.
        if let Ok(tree) = fs.tree(self.tree_sort) {
            self.vault.update(cx, |vault, cx| {
                if vault.tree != tree {
                    vault.tree = tree;
                    cx.notify();
                }
            });
        }
    }

    // ----- Painéis laterais e vistas -----

    /// A vista registrada `id`, construída na primeira vez.
    fn view(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyView> {
        let spec = cx.global::<ViewRegistry>().get(id)?;
        if let Some(view) = self.views.get(spec.id) {
            return Some(view.clone());
        }
        let context = PanelContext {
            workspace: cx.weak_entity(),
            vault: self.vault.clone(),
            index: self.index.clone(),
            store: self.store.clone(),
        };
        let before = window.focused(cx);
        let view = (spec.build)(&context, window, cx);
        if let Some(focus) = window.focused(cx)
            && before.as_ref() != Some(&focus)
        {
            self.view_focus.insert(spec.id, focus);
        }
        self.views.insert(spec.id, view.clone());
        Some(view)
    }

    /// Mostra uma vista registrada, onde quer que ela more.
    pub fn open_view(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(spec) = cx.global::<ViewRegistry>().get(id) else {
            return;
        };
        match spec.placement {
            Placement::Left => {
                self.left_view = spec.id;
                self.left_open = true;
            }
            Placement::Right => {
                self.right_view = Some(spec.id);
                self.right_open = true;
            }
            Placement::Main => self.open_view_tab(spec.id, window, cx),
        }
        cx.notify();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.left_open = !self.left_open;
        cx.notify();
    }

    /// A vista do painel direito, se ele está aberto.
    pub fn open_right_view(&self) -> Option<&'static str> {
        self.right_view.filter(|_| self.right_open)
    }

    pub fn toggle_right_sidebar(&mut self, cx: &mut Context<Self>) {
        self.right_open = !self.right_open;
        cx.notify();
    }

    /// Menções sem link calculadas pelo painel de backlinks (para os testes).
    pub fn unlinked_mention_count(&self, cx: &App) -> usize {
        let view = self.views.get("backlinks");
        let view =
            view.and_then(|view| view.clone().downcast::<views::backlinks::Backlinks>().ok());
        view.map_or(0, |view| view.read(cx).mention_count())
    }

    /// Resolvidos, sem destino e menções do painel de links de saída (para os testes).
    pub fn outgoing_counts(&self, cx: &App) -> (usize, usize, usize) {
        let view = self.views.get("outgoing");
        let view = view.and_then(|view| view.clone().downcast::<views::outgoing::Outgoing>().ok());
        view.map_or((0, 0, 0), |view| view.read(cx).counts())
    }

    /// Abre a busca no vault com o cursor no campo.
    pub fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_view("search", window, cx);
        let view = self
            .view("search", window, cx)
            .and_then(|view| view.downcast::<views::search::SearchView>().ok());
        if let Some(view) = view {
            // Depois do desenho que põe o campo na tela.
            window.defer(cx, move |window, cx| {
                view.update(cx, |view, cx| view.focus_input(window, cx));
            });
        }
    }

    /// Põe ou tira a nota dos favoritos do vault.
    pub fn toggle_favorite(&mut self, path: &VaultPath, cx: &mut Context<Self>) {
        if self.fs(cx).is_some() {
            self.store
                .update(cx, |store, cx| store.toggle_favorite(path, cx));
        }
    }

    pub fn toggle_active_favorite(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.active_path() {
            self.toggle_favorite(&path, cx);
        }
    }

    // ----- Comandos -----

    fn run_command(&mut self, action: &RunCommand, window: &mut Window, cx: &mut Context<Self>) {
        // Um atalho que o usuário trocou: a tecla segue para quem vier depois.
        if action.generation != cx.global::<shell::Commands>().generation {
            cx.propagate();
            return;
        }
        shell::run(self, &action.id, window, cx);
    }

    pub fn quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.tab_ids();
        self.with_saved(ids, window, cx, Box::new(|_, _, cx| cx.quit()));
    }

    /// Sai como [`Self::quit`], perguntando pelo que não foi salvo, e abre de
    /// novo já na versão baixada.
    pub fn restart_to_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.tab_ids();
        self.with_saved(
            ids,
            window,
            cx,
            Box::new(|_, _, cx| {
                update::relaunch_on_exit();
                cx.quit();
            }),
        );
    }

    /// "Procurar atualizações": diz num aviso o que encontrou.
    pub fn check_for_updates(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let check = update::check_now(cx);
        cx.spawn_in(window, async move |_, cx| {
            let status = check.await;
            cx.update(|window, cx| {
                let message = update::describe(&status);
                window.push_notification(Notification::info(message), cx);
            })
            .ok();
        })
        .detach();
    }
}

impl Focusable for Workspace {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
