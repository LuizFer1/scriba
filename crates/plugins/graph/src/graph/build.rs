//! Montagem da vista: campos, assinaturas e estado inicial.

use super::*;

impl GraphView {
    pub fn new(context: &PanelContext, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let scan = vault_scan::shared(cx);
        let mut input = |key: &str, cx: &mut Context<Self>| {
            let placeholder = t(key);
            cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
        };
        let text = input("graph.search.notes", cx);
        let tag = input("graph.tag", cx);
        let folder = input("graph.folder", cx);
        let on_input = |this: &mut Self,
                        _: &Entity<InputState>,
                        event: &InputEvent,
                        _: &mut Window,
                        cx: &mut Context<Self>| {
            if matches!(event, InputEvent::Change) {
                this.refilter(cx);
            }
        };
        let subscriptions = vec![
            cx.subscribe_in(&text, window, on_input),
            cx.subscribe_in(&tag, window, on_input),
            cx.subscribe_in(&folder, window, on_input),
            cx.observe(&context.index, |this, _, cx| {
                if this.mode == Mode::Notes {
                    this.invalidate(cx);
                }
            }),
            cx.observe(&context.store, |this, _, cx| this.invalidate(cx)),
            // O modo Tarefas e a aba dele vão e voltam com o plugin.
            cx.observe_global::<AppState>(|this, cx| {
                if !has_task_mode(cx) {
                    this.set_mode(Mode::Notes, cx);
                }
                cx.notify();
            }),
            cx.observe(&scan, |this, _, cx| {
                if this.mode == Mode::Tasks {
                    this.invalidate(cx);
                }
            }),
            cx.observe(&context.vault, |this, vault, cx| {
                // O modelo avisa a cada aba, pasta aberta ou arquivo: o grafo
                // vem do índice e do scan, e daqui só o vault e a nota em foco.
                let vault = vault.read(cx);
                let root = vault.fs.as_ref().map(|fs| fs.root().to_owned());
                let active = vault.active.clone();
                if root != this.root {
                    this.root = root;
                    this.data = Arc::default();
                    this.positions = Arc::default();
                    this.invalidate(cx);
                }
                if active.is_some() && active != this.active {
                    this.active = active;
                    if this.local && this.mode == Mode::Notes {
                        this.refilter(cx);
                    } else {
                        // Só o anel da nota em foco muda.
                        cx.notify();
                    }
                }
            }),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        cx.on_release_in(window, |this, window, _| {
            let last = this.drawn.take().map(|drawn| drawn.image);
            for image in this.retired.drain(..).chain(last) {
                let _ = window.drop_image(image);
            }
        })
        .detach();
        Self {
            workspace: context.workspace.clone(),
            vault: context.vault.clone(),
            index: context.index.clone(),
            store: context.store.clone(),
            scan,
            mode: Mode::Notes,
            text,
            tag,
            folder,
            panel: true,
            ghosts: true,
            tags: true,
            properties: false,
            color_by: ColorBy::None,
            regroup: false,
            done: true,
            local: false,
            hops: 1,
            active: context
                .vault
                .read(cx)
                .active
                .clone()
                .or_else(|| scriba_shell::views::runtime::last_note(cx)),
            data: Arc::default(),
            positions: Arc::default(),
            pinned: Vec::new(),
            stale: true,
            saved: Positions::default(),
            loaded: None,
            written: String::new(),
            writes: 0,
            layout: None,
            running: None,
            generation: 0,
            builds: 0,
            reset: false,
            alpha: 0.,
            root: context
                .vault
                .read(cx)
                .fs
                .as_ref()
                .map(|fs| fs.root().to_owned()),
            commands: Vec::new(),
            camera: Camera::default(),
            follow: true,
            bounds: Rc::default(),
            drawn: None,
            drawing: None,
            waiting: None,
            revision: 0,
            images: 0,
            retired: Vec::new(),
            paint: None,
            drag: None,
            hover: None,
            notice: None,
            notice_timer: None,
            link_tasks: Vec::new(),
            preview: None,
            menu_target: None,
            focus,
            _subscriptions: subscriptions,
        }
    }
}
