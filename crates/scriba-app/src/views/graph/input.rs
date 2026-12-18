//! Mouse, zoom, arrasto, vínculos e menu de contexto.

use super::*;
use crate::workspace::PreviewAt;

impl GraphView {
    pub(super) fn size(&self) -> [f32; 2] {
        let size = self.bounds.get().size;
        [f32::from(size.width), f32::from(size.height)]
    }

    /// Posição do ponteiro dentro da área.
    pub(super) fn local_point(&self, position: gpui_kit::Point<Pixels>) -> [f32; 2] {
        let origin = self.bounds.get().origin;
        [
            f32::from(position.x - origin.x),
            f32::from(position.y - origin.y),
        ]
    }

    pub(super) fn node_at(&self, at: [f32; 2]) -> Option<usize> {
        let world = self.camera.to_world(at, self.size());
        hit(&self.data, &self.positions, world, 4. / self.camera.zoom)
    }

    pub(super) fn zoom(&mut self, factor: f32, at: Option<[f32; 2]>, cx: &mut Context<Self>) {
        let size = self.size();
        let at = at.unwrap_or([size[0] / 2., size[1] / 2.]);
        self.follow = false;
        self.end_preview(cx);
        self.camera.zoom_at(factor, at, size);
        cx.notify();
    }

    pub(super) fn pan(&mut self, delta: [f32; 2], cx: &mut Context<Self>) {
        self.follow = false;
        self.end_preview(cx);
        self.camera.pan(delta);
        cx.notify();
    }

    pub(super) fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.focus.focus(window, cx);
        let at = self.local_point(event.position);
        self.clear_notice();
        // O menu do kit é montado depois deste clique e lê o alvo daqui.
        if event.button == MouseButton::Right {
            self.drag = None;
            self.end_preview(cx);
            self.menu_target = match self.node_at(at) {
                Some(node) => Some(MenuTarget::Node(node)),
                None => self.edge_at(at).map(MenuTarget::Edge),
            };
            cx.notify();
            return;
        }
        match self.node_at(at) {
            Some(node) => {
                let link = self.mode == Mode::Tasks && event.modifiers.shift;
                self.link_tasks = if link {
                    self.services.scan.read(cx).tasks().cloned().collect()
                } else {
                    Vec::new()
                };
                self.preview = None;
                self.end_preview(cx);
                self.drag = Some(Drag::Node {
                    node,
                    start: at,
                    moved: false,
                    at,
                    link,
                    alpha: self.alpha,
                });
            }
            None => {
                self.drag = Some(Drag::Pan {
                    last: at,
                    moved: false,
                });
            }
        }
        cx.notify();
    }

    /// O ponteiro saiu da área do grafo: sem arrasto, o nó sob ele não vale mais.
    pub(super) fn leave_area(&mut self, cx: &mut Context<Self>) {
        if self.drag.is_none() {
            self.hover = None;
            self.end_preview(cx);
            cx.notify();
        }
    }

    pub(super) fn end_preview(&self, cx: &mut Context<Self>) {
        self.workspace
            .update(cx, |workspace, cx| workspace.end_preview(cx))
            .ok();
    }

    /// Mostra a prévia da nota do nó sob o ponteiro, ou fecha a que havia.
    /// Nó fantasma ou tag não têm nota.
    fn preview_hovered(&self, cx: &mut Context<Self>) {
        let target = self.hover.and_then(|node| {
            let (path, at) = match &self.data.nodes.get(node)?.source {
                NodeSource::Note(path) => (path.clone(), PreviewAt::Start),
                NodeSource::Task(key) => (key.path.clone(), PreviewAt::Line(key.line)),
                _ => return None,
            };
            let center = self.node_on_screen(node)?;
            let reach = px(self.data.radius(node) * self.camera.zoom);
            Some((
                path,
                at,
                Bounds::centered_at(center, size(reach * 2., reach * 2.)),
            ))
        });
        self.workspace
            .update(cx, |workspace, cx| match target {
                Some((path, at, bounds)) => workspace.preview_note(&path, at, bounds, cx),
                None => workspace.end_preview(cx),
            })
            .ok();
    }

    /// A aresta de dependência sob o ponteiro.
    pub(super) fn edge_at(&self, at: [f32; 2]) -> Option<usize> {
        let world = self.camera.to_world(at, self.size());
        edge_hit(&self.data, &self.positions, world, 5. / self.camera.zoom)
    }

    pub(super) fn mouse_move(&mut self, event: &MouseMoveEvent, cx: &mut Context<Self>) {
        let at = self.local_point(event.position);
        // O botão foi solto sem que a área visse.
        if event.pressed_button.is_none() {
            self.abandon_drag(cx);
        }
        match self.drag {
            Some(Drag::Pan { last, .. }) => {
                self.drag = Some(Drag::Pan {
                    last: at,
                    moved: true,
                });
                self.pan([at[0] - last[0], at[1] - last[1]], cx);
            }
            Some(Drag::Node {
                node,
                start,
                moved,
                link,
                alpha,
                ..
            }) => {
                let moved = moved || (at[0] - start[0]).hypot(at[1] - start[1]) > 3.;
                self.drag = Some(Drag::Node {
                    node,
                    start,
                    moved,
                    at,
                    link,
                    alpha,
                });
                if !moved {
                    return;
                }
                self.follow = false;
                if link {
                    let over = self.node_at(at).filter(|&over| over != node);
                    if over != self.hover {
                        self.hover = over;
                        self.preview = over.map(|over| (over, self.preview_link(node, over)));
                    }
                    cx.notify();
                } else {
                    self.place(node, at, cx);
                }
            }
            None => {
                let hover = self.node_at(at);
                if hover != self.hover {
                    self.hover = hover;
                    self.preview_hovered(cx);
                    cx.notify();
                }
            }
        }
    }

    /// Fim de um arrasto que moveu `node`. Um nó preso fica preso no lugar
    /// novo; os outros só mudam de lugar.
    pub(super) fn let_go(&mut self, node: usize, alpha: f32, cx: &mut Context<Self>) {
        if !self.is_pinned(node) {
            self.command(node, Command::Drop(alpha), cx);
        }
        self.save_positions(cx);
        self.hover = None;
    }

    /// Encerra um arrasto cujo botão subiu fora da área: o nó fica onde estava
    /// por último e nenhuma ligação é criada.
    pub(super) fn abandon_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        if let Drag::Node {
            node,
            moved: true,
            link,
            alpha,
            ..
        } = drag
        {
            if link {
                self.hover = None;
            } else {
                self.let_go(node, alpha, cx);
            }
        }
        self.preview = None;
        self.link_tasks = Vec::new();
        cx.notify();
    }

    /// A tarefa de um nó.
    pub(super) fn task_key(&self, node: usize) -> Option<TaskKey> {
        match &self.data.nodes.get(node)?.source {
            NodeSource::Task(key) => Some(key.clone()),
            _ => None,
        }
    }

    /// Olha todas as tarefas, e não só as do grafo filtrado: um ciclo pode
    /// passar por uma que não está à vista.
    pub(super) fn preview_link(&self, from: usize, to: usize) -> LinkPreview {
        let position = |node: usize| {
            let key = self.task_key(node)?;
            self.link_tasks
                .iter()
                .position(|task| task.line == key.line && task.path == Path::new(key.path.as_str()))
        };
        let (Some(from), Some(to)) = (position(from), position(to)) else {
            return LinkPreview::Invalid;
        };
        match add_dependency(&self.link_tasks, from, to) {
            Ok(edits) if edits.is_empty() => LinkPreview::Present,
            Ok(_) => LinkPreview::Valid,
            Err(TaskError::WouldCycle) => LinkPreview::Cycle,
            Err(_) => LinkPreview::Invalid,
        }
    }

    pub(super) fn mouse_up(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = self.local_point(event.position);
        match self.drag.take() {
            // A caixa do cartão marca a tarefa; o resto abre a linha.
            Some(Drag::Node {
                node, moved: false, ..
            }) if self.on_check(node, at) => self.toggle(node, window, cx),
            Some(Drag::Node {
                node, moved: false, ..
            }) => self.open(node, window, cx),
            Some(Drag::Node {
                node, link: true, ..
            }) => {
                if let Some(target) = self.node_at(at).filter(|&over| over != node) {
                    self.link(node, target, window, cx);
                }
                self.hover = None;
            }
            Some(Drag::Node { node, alpha, .. }) => {
                self.place(node, at, cx);
                self.let_go(node, alpha, cx);
            }
            _ => {}
        }
        self.preview = None;
        self.link_tasks = Vec::new();
        cx.notify();
    }

    /// Abre a nota do nó, ou a tarefa na sua linha.
    pub(super) fn open(&mut self, node: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(node) = self.data.nodes.get(node) else {
            return;
        };
        let source = node.source.clone();
        if let NodeSource::Tag(name) = &source {
            let name = name.clone();
            self.tag
                .update(cx, |input, cx| input.set_value(name, window, cx));
            self.refilter(cx);
            return;
        }
        let workspace = self.workspace.clone();
        // Adiado: abrir a aba mexe nesta vista enquanto ela trata o clique.
        window.defer(cx, move |window, cx| {
            workspace
                .update(cx, |workspace, cx| match &source {
                    NodeSource::Note(path) => workspace.open_note(path, false, window, cx),
                    NodeSource::Task(key) => {
                        let found = key.raw.trim_start();
                        workspace.open_line(&key.path, key.line, Some(found), window, cx);
                    }
                    // Uma tag vira o filtro; o clique vem logo abaixo.
                    NodeSource::Tag(_) => {}
                    // Como no Obsidian, o clique cria a nota que falta.
                    NodeSource::Ghost(target) => {
                        let origin = {
                            let index = workspace.index().read(cx);
                            let data = index.data();
                            let wanted = ghost_key(target);
                            data.links
                                .unresolved()
                                .into_iter()
                                .find(|found| ghost_key(&found.link.target) == wanted)
                                .map(|found| {
                                    (found.source.clone(), found.link.kind == LinkKind::Wiki)
                                })
                        };
                        if let Some((source, wiki)) = origin {
                            workspace.create_missing(&source, target, wiki, window, cx);
                        }
                    }
                })
                .ok();
        });
    }

    pub(super) fn clear_notice(&mut self) {
        self.notice = None;
        self.notice_timer = None;
    }

    /// Mostra o que um edit de dependência deu.
    pub(super) fn report(&mut self, error: &EditError, cx: &mut Context<Self>) {
        self.notice_timer = None;
        self.notice = Some(Notice::Error(match error {
            EditError::Task(TaskError::WouldCycle) => t("graph.error.cycle"),
            EditError::Task(TaskError::AmbiguousId) => t("graph.error.ambiguous"),
            error => t(error.key()),
        }));
        cx.notify();
    }

    /// `from` passa a depender de `to`.
    pub(super) fn link(
        &mut self,
        from: usize,
        to: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let label = |node: usize| short(self.data.nodes.get(node).map_or("", |n| &n.label));
        let text = tf(
            "graph.linked",
            &[("from", &label(from)), ("to", &label(to))],
        );
        let (Some(from), Some(to)) = (self.task_key(from), self.task_key(to)) else {
            return;
        };
        let (workspace, view) = (self.workspace.clone(), cx.entity());
        window.defer(cx, move |window, cx| {
            let outcome = workspace.update(cx, |workspace, cx| {
                link_tasks(workspace, &from, &to, window, cx)
            });
            view.update(cx, |this, cx| match outcome {
                Ok(Ok(Some((from, to)))) => {
                    this.notice = Some(Notice::Linked { text, from, to });
                    this.notice_timer = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(NOTICE_TIME).await;
                        this.update(cx, |this, cx| {
                            this.notice = None;
                            cx.notify();
                        })
                        .ok();
                    }));
                    cx.notify();
                }
                Ok(Err(error)) => this.report(&error, cx),
                Ok(Ok(None)) | Err(_) => {}
            });
        });
    }

    /// Tira a dependência de `from` em `to`.
    pub(super) fn unlink(
        &mut self,
        from: TaskKey,
        to: TaskKey,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.clear_notice();
        let (workspace, view) = (self.workspace.clone(), cx.entity());
        window.defer(cx, move |window, cx| {
            let outcome = workspace.update(cx, |workspace, cx| {
                unlink_tasks(workspace, &from, &to, window, cx)
            });
            if let Ok(Err(error)) = outcome {
                view.update(cx, |this, cx| this.report(&error, cx));
            }
        });
        cx.notify();
    }

    pub(super) fn undo_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Notice::Linked { from, to, .. }) = self.notice.take() {
            self.unlink(from, to, window, cx);
        }
    }

    /// Os itens do menu do botão direito, para o que foi clicado.
    pub(super) fn context_menu(&self, menu: PopupMenu, view: &Entity<Self>) -> PopupMenu {
        let Some(target) = self.menu_target else {
            return menu;
        };
        let item = |label: SharedString, run: MenuRun| {
            let view = view.downgrade();
            PopupMenuItem::new(label).on_click(move |_, window, cx| {
                view.update(cx, |this, cx| run(this, window, cx)).ok();
            })
        };
        let mut menu = menu;
        if let MenuTarget::Node(node) = target {
            let pinned = self.is_pinned(node);
            let label = if pinned { "graph.unpin" } else { "graph.pin" };
            // Pela chave: o grafo pode ser remontado com o menu aberto.
            if let Some(key) = self.data.nodes.get(node).map(|n| n.key.clone()) {
                menu = menu.item(item(
                    t(label),
                    Box::new(move |this, _, cx| {
                        if let Some(node) = this.data.find(&key) {
                            this.set_pinned(node, !pinned, cx);
                        }
                    }),
                ));
            }
        }
        let edges = self.data.edges.iter().enumerate().filter(|(i, edge)| {
            edge.style == EdgeStyle::Depends
                && match target {
                    MenuTarget::Edge(at) => at == *i,
                    MenuTarget::Node(node) => {
                        edge.from as usize == node || edge.to as usize == node
                    }
                }
        });
        for (_, edge) in edges {
            let (from, to) = (edge.from as usize, edge.to as usize);
            let (Some(from_key), Some(to_key)) = (self.task_key(from), self.task_key(to)) else {
                continue;
            };
            let name = |node: usize| short(self.data.nodes.get(node).map_or("", |n| &n.label));
            let label = tf("graph.unlink", &[("from", &name(from)), ("to", &name(to))]);
            menu = menu.item(item(
                label,
                Box::new(move |this, window, cx| {
                    this.unlink(from_key.clone(), to_key.clone(), window, cx);
                }),
            ));
        }
        menu
    }
}
