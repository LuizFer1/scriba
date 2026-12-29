//! A janela do Scriba: um vault, as abas em painéis e as barras laterais.

mod api;
mod attachments;
pub use attachments::{
    Attached, Deferred, Place, attach_to_disk, image_file, insert_below_on_disk, is_image_file,
};
mod bar_menu;
mod block_complete;
pub mod block_focus;
pub mod blocks;
pub mod chrome;
pub mod clock;
mod dialogs;
mod disabled_file;
pub mod document;
mod empty_pane;
pub mod external;
pub mod external_dialog;
pub mod file_kinds;
mod file_tree;
mod first_run;
pub mod fs;
pub mod history;
mod hover_preview;
pub mod index;
pub mod inline_title;
mod leaving;
mod link_complete;
mod link_target;
pub mod linking;
mod moving;
mod navigation;
pub mod note_view;
mod obsidian_prompt;
mod opening;
pub mod overlay;
pub(crate) mod palette;
pub mod pane_header;
pub mod panel_parts;
pub mod panels;
pub mod panes;
mod plugins;
mod rail;
mod refactor;
mod render;
mod saving;
mod session;
mod sidebars;
mod status_bar;
pub use dialogs::switch_plugin;
pub(crate) use rail::rail_items;
pub mod status_items;
pub(crate) use status_items::status_items;
pub mod store;
mod tab_bar;
mod tab_events;
mod tab_menu;
pub mod tabs;
mod title_bar;
mod update_notice;
pub use panel_parts::{empty_state, field, primary_command, run_command};
pub use render::shortcut;
pub mod watcher;
mod welcome;
mod workspaces;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use gpui_kit::assets::IconName;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::vault::{TreeSort, VaultPath};

use crate::app::{self, AppState, Launch};
use crate::commands::shell::{self, RunCommand};
use crate::guests;
use crate::i18n::{t, tf};
use crate::plugins::Registrar;
use crate::single_instance::Request;
use crate::update;
use crate::views::runtime;
use block_focus::BlockFocus;
use blocks::{BlockContext, BlockHost};
use file_kinds::file_kinds;
use fs::{FsError, VaultFs};
use index::{Scope, VaultIndex};
pub use palette::{FilePick, LinkRun};
use panels::{PanelContext, Placement, VaultMode, VaultModel, ViewSpec, register_view};
use panes::Panes;
use store::VaultStore;
use tabs::Tab;

/// As vistas que o próprio aplicativo registra além das configurações.
pub fn register_views(cx: &mut Registrar) {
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
}

pub struct Workspace {
    vault: Entity<VaultModel>,
    index: Entity<VaultIndex>,
    resolver_epoch: u64,
    /// Os `^id` que as sugestões de bloco abertas gravariam.
    block_requests: block_complete::BlockRequests,
    /// Quem desenha os blocos de código registrados.
    blocks: Vec<Box<dyn BlockHost>>,
    /// O foco do teclado entre os itens dos blocos.
    block_focus: Entity<BlockFocus>,
    preview: hover_preview::HoverPreview,
    tree_sort: TreeSort,
    store: Entity<VaultStore>,
    focus: FocusHandle,
    panes: Panes<Tab>,
    next_tab: u64,
    /// Modo das próximas notas abertas.
    left_open: bool,
    right_open: bool,
    /// O usuário ainda não abriu nem fechou o painel direito: ele segue a largura da janela.
    right_auto: bool,
    /// A versão pronta já avisada nesta janela.
    announced_update: Option<scriba_core::update::Version>,
    left_view: &'static str,
    right_view: Option<&'static str>,
    /// Vistas registradas já construídas nesta janela.
    views: HashMap<&'static str, AnyView>,
    /// O foco que cada vista tomou ao ser construída, devolvido quando a sua
    /// aba volta a ser a ativa.
    view_focus: HashMap<&'static str, FocusHandle>,
    first_run: first_run::FirstRun,
    /// A preferência de plugins que a janela já aplicou.
    plugins: BTreeMap<String, bool>,
    /// Os convidados que a janela já conhece, pela revisão da lista.
    guests: u64,
    /// O vault normal aberto antes de entrar no modo avulso, para "Voltar para".
    previous_vault: Option<PathBuf>,
    watch: Option<watcher::Handle>,
    /// Quando o texto de uma nota mudou pela última vez, nesta janela.
    edited_at: Option<jiff::Timestamp>,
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
        let owner = cx.weak_entity();
        let context = BlockContext {
            panel: PanelContext {
                view: "",
                workspace: owner.clone(),
                vault: vault.clone(),
                index: index.clone(),
                store: store.clone(),
            },
            focus: cx.new(|_| BlockFocus::new(owner)),
        };
        let blocks = blocks::hosts(&context, cx);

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
                    cx.defer(runtime::focused);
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
            blocks,
            block_focus: context.focus,
            preview: Default::default(),
            tree_sort: TreeSort::default(),
            store,
            focus,
            panes: Panes::default(),
            next_tab: 0,
            left_open: true,
            right_open: false,
            right_auto: true,
            announced_update: None,
            left_view: "files",
            right_view: None,
            views: HashMap::new(),
            view_focus: HashMap::new(),
            first_run: first_run::FirstRun::new(cx),
            plugins: app::settings(cx).plugins.clone(),
            guests: guests::revision(cx),
            previous_vault: None,
            watch: None,
            edited_at: None,
            bounds_task: None,
            _midnight: cx.spawn(async move |this, cx| {
                loop {
                    let wait = clock::until_tomorrow(&jiff::Zoned::now());
                    cx.background_executor().timer(wait).await;
                    if this.update(cx, |this, cx| this.refresh_today(cx)).is_err() {
                        break;
                    }
                }
            }),
            _subscriptions: subscriptions,
        }
    }

    /// A janela inicial: o pedido inicial, o último vault ou a primeira execução.
    pub fn launch(launch: Launch, window: &mut Window, cx: &mut Context<Self>) -> Self {
        app::apply_appearance(Some(window), cx);
        let mut this = Self::new(window, cx);
        if !matches!(launch.request, None | Some(Request::Activate)) {
            this.first_run.postpone();
        }
        // Depois que a janela existir: um erro precisa dela para ser mostrado.
        cx.defer_in(window, move |this, window, cx| {
            // Abrir um arquivo não cai no último vault: se o arquivo não abriu
            // (caminho errado, pergunta do `.obsidian/` pendente), a janela fica
            // sem vault, com o aviso, em vez de parecer que ele abriu ali.
            let named = matches!(launch.request, Some(Request::Open(_)));
            match launch.request {
                Some(Request::Open(path)) => this.open_external(&path, window, cx),
                Some(Request::Run(external)) => this.run_external(external, window, cx),
                Some(Request::Changed(paths)) => this.external_changed(paths, window, cx),
                Some(Request::Activate) | None => {}
            }
            if !named
                && this.fs(cx).is_none()
                && let Some(last) = app::settings(cx).last_vault.clone()
                && last.is_dir()
            {
                this.open_vault(&last, VaultMode::Normal, window, cx);
            }
        });
        this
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

    /// Quando se escreveu pela última vez numa nota.
    pub fn edited_at(&self) -> Option<jiff::Timestamp> {
        self.edited_at
    }

    pub fn fs(&self, cx: &App) -> Option<VaultFs> {
        self.vault.read(cx).fs.clone()
    }

    pub fn toast_error(&self, message: SharedString, window: &mut Window, cx: &mut App) {
        window.push_notification(Notification::error(message).title(t("error.title")), cx);
    }

    /// A vista da nota em foco.
    pub fn active_view(&self) -> Option<Entity<note_view::NoteView>> {
        self.active_note().map(|note| note.view.clone())
    }

    pub fn report(&self, error: FsError, window: &mut Window, cx: &mut App) {
        let message = match error {
            FsError::NameEmpty | FsError::NameInvalid | FsError::Exists => cause(error),
            error => tf("error.io", &[("error", &cause(error))]),
        };
        self.toast_error(message, window, cx);
    }

    // ----- Vault -----

    /// Troca de vault depois de resolver o que não foi gravado.
    pub fn switch_vault(
        &mut self,
        root: PathBuf,
        mode: VaultMode,
        then_open: Option<VaultPath>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let then = then_open.map(|note| -> tabs::Then {
            Box::new(move |this, window, cx| this.open_note(&note, false, window, cx))
        });
        self.switch_vault_then(root, mode, then, window, cx);
    }

    /// Como `switch_vault`, com uma continuação que só roda se o vault abriu.
    pub(crate) fn switch_vault_then(
        &mut self,
        root: PathBuf,
        mode: VaultMode,
        then: Option<tabs::Then>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_all_saved(
            window,
            cx,
            Box::new(move |this, window, cx| {
                if this.open_vault(&root, mode, window, cx)
                    && let Some(then) = then
                {
                    then(this, window, cx);
                }
            }),
        );
    }

    /// Fecha o que está aberto (já gravado) e abre `root`.
    fn open_vault(
        &mut self,
        root: &Path,
        mode: VaultMode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        // A ordem da árvore vem da configuração do vault; o store só abre depois da listagem.
        let sort = store::saved_tree_sort(root);
        let extensions = file_kinds(cx).extensions();
        let Some((fs, tree)) = VaultFs::open_as(root, mode)
            .and_then(|fs| fs.tree(sort, &extensions).map(|tree| (fs, tree)))
            .ok()
        else {
            let message = tf("error.vault", &[("path", &root.display().to_string())]);
            self.toast_error(message, window, cx);
            return false;
        };
        self.store.update(cx, |store, cx| {
            store.open(fs.root(), !mode.is_standalone(), cx)
        });
        self.tree_sort = sort;
        let root = fs.root().to_owned();
        self.watch = watcher::Handle::start(&root, mode, window, cx);
        self.index
            .update(cx, |index, cx| index.open(root.clone(), mode, cx));

        self.previous_vault = self.vault_to_return_to(mode, cx);
        let session = self.session_for(&root, mode, cx);
        self.vault.update(cx, |vault, cx| {
            *vault = VaultModel {
                fs: Some(fs),
                tree,
                active: None,
                expanded: Default::default(),
                mode,
            };
            cx.notify();
        });
        self.apply_session(&session, window, cx);
        if !mode.is_standalone() {
            app::update_settings(cx, |settings| {
                settings.remember_vault(&root, jiff::Timestamp::now().as_second());
                settings.last_vault = Some(root.clone());
            });
        }
        self.after_tab_change(window, cx);
        true
    }

    /// O vault a que "Voltar para" leva: o normal que estava aberto ao entrar
    /// no modo avulso (mantido de um avulso para outro), nenhum fora dele.
    fn vault_to_return_to(&self, mode: VaultMode, cx: &App) -> Option<PathBuf> {
        if !mode.is_standalone() {
            return None;
        }
        let vault = self.vault.read(cx);
        match (&vault.fs, vault.mode.is_standalone()) {
            (Some(fs), false) => Some(fs.root().to_owned()),
            _ => self.previous_vault.clone(),
        }
    }

    /// Reabre o vault de antes do modo avulso, com a sessão que ele tinha.
    pub fn back_to_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(root) = self.previous_vault.clone() {
            self.switch_vault(root, VaultMode::Normal, None, window, cx);
        }
    }

    pub fn close_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.fs(cx).is_none() {
            return;
        }
        self.with_all_saved(
            window,
            cx,
            Box::new(|this, window, cx| {
                this.watch = None;
                this.previous_vault = None;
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
                    this.switch_vault(root, VaultMode::Normal, None, window, cx)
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

    pub fn refresh_tree(&mut self, cx: &mut Context<Self>) {
        let Some(fs) = self.fs(cx) else { return };
        // Uma falha passageira mantém a árvore que já se mostrava.
        if let Ok(tree) = fs.tree(self.tree_sort, &file_kinds(cx).extensions()) {
            self.vault.update(cx, |vault, cx| {
                if vault.tree != tree {
                    vault.tree = tree;
                    cx.notify();
                }
            });
        }
    }

    fn run_command(&mut self, action: &RunCommand, window: &mut Window, cx: &mut Context<Self>) {
        // Um atalho que o usuário trocou: a tecla segue para quem vier depois.
        if action.generation != cx.global::<shell::Commands>().generation {
            cx.propagate();
            return;
        }
        shell::run(self, &action.id, window, cx);
    }

    pub fn quit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_all_saved_to_exit(window, cx, Box::new(|_, _, cx| cx.quit()));
    }

    /// Sai como [`Self::quit`], perguntando pelo que não foi salvo, e abre de
    /// novo já na versão baixada.
    pub fn restart_to_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.with_all_saved_to_exit(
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
