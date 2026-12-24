//! Posições, layout e reconstrução do grafo.

use super::*;

impl GraphView {
    pub(super) fn cache_file(&self, cx: &App) -> Option<PathBuf> {
        let vault = self.vault.read(cx);
        // Um arquivo avulso não ganha pasta `.scriba`.
        if vault.mode.is_standalone() {
            return None;
        }
        let root = vault.fs.as_ref()?.root();
        Some(root.join(".scriba").join("graph").join(self.mode.file()))
    }

    pub(super) fn load_positions(&mut self, cx: &App) {
        let root = self
            .vault
            .read(cx)
            .fs
            .as_ref()
            .map(|fs| fs.root().to_owned());
        let Some(root) = root else {
            self.saved = Positions::default();
            self.loaded = None;
            return;
        };
        let wanted = Some((root, self.mode));
        if self.loaded == wanted {
            return;
        }
        self.written = self
            .cache_file(cx)
            .and_then(|file| std::fs::read_to_string(file).ok())
            .unwrap_or_default();
        self.saved = Positions::parse(&self.written);
        self.loaded = wanted;
    }

    /// Junta as posições atuais às guardadas e grava, se algo mudou.
    pub(super) fn save_positions(&mut self, cx: &mut Context<Self>) {
        if self.is_local() {
            return;
        }
        let loaded_here = self
            .loaded
            .as_ref()
            .is_some_and(|(_, mode)| *mode == self.mode);
        if !loaded_here {
            return;
        }
        // Um desenho pela metade não é guardado: na volta ele ficaria assim.
        // Os pontos presos têm lugar certo e vão sempre.
        let settled = self.is_settled();
        for (i, (node, p)) in self
            .data
            .nodes
            .iter()
            .zip(self.positions.iter())
            .enumerate()
        {
            let pinned = self.pinned.get(i).copied().unwrap_or(false);
            if !(settled || pinned) {
                if let Some(saved) = self.saved.nodes.get_mut(&node.key) {
                    saved.pinned = false;
                }
                continue;
            }
            // Uma casa decimal: o arquivo fica menor e muda menos.
            let round = |v: f32| (v * 10.).round() / 10.;
            self.saved.nodes.insert(
                node.key.clone(),
                Saved {
                    x: round(p[0]),
                    y: round(p[1]),
                    pinned,
                },
            );
        }
        // Com o grafo inteiro à vista, o que não está nele não existe mais.
        if settled && self.shows_everything(cx) {
            let present: HashSet<&str> = self.data.nodes.iter().map(|n| n.key.as_str()).collect();
            // Com os nós de tag escondidos, o lugar deles continua guardado.
            let hidden_tags = self.mode == Mode::Notes && !self.tags;
            self.saved.nodes.retain(|key, _| {
                present.contains(key.as_str()) || (hidden_tags && key.starts_with('*'))
            });
        }
        let json = self.saved.to_json();
        let Some(file) = self.cache_file(cx) else {
            return;
        };
        if json == self.written || self.saved.nodes.is_empty() {
            return;
        }
        self.written.clone_from(&json);
        self.writes += 1;
        let temporary = file.with_extension(format!("tmp{}", self.writes));
        cx.background_spawn(async move {
            // É um cache: se não der para gravar, o layout é refeito depois.
            let Some(folder) = file.parent() else {
                return;
            };
            if std::fs::create_dir_all(folder).is_ok()
                && std::fs::write(&temporary, json).is_ok()
                && std::fs::rename(&temporary, &file).is_err()
            {
                let _ = std::fs::remove_file(&temporary);
            }
        })
        .detach();
    }

    /// Sem layout rodando nem comando esperando por ele.
    pub(super) fn is_settled(&self) -> bool {
        self.running.is_none()
            && self.commands.is_empty()
            && self.layout.as_ref().is_none_or(Layout::settled)
    }

    /// O grafo montado é o completo deste modo.
    pub(super) fn shows_everything(&self, cx: &App) -> bool {
        let unfiltered = !self.has_filter(cx);
        let complete = match self.mode {
            Mode::Notes => self.ghosts && !self.local && self.index.read(cx).is_ready(),
            Mode::Tasks => self.done && self.services.scan.read(cx).is_ready(),
        };
        !self.stale && unfiltered && complete
    }

    pub(super) fn build(&self, cx: &App) -> GraphData {
        let filter = self.filter(cx);
        match self.mode {
            Mode::Notes => {
                let index = self.index.read(cx);
                let data = index.data();
                let local = match (&self.active, self.local) {
                    (Some(active), true) => Some((active, self.hops)),
                    _ => None,
                };
                notes_graph(&data.links, &filter, local)
            }
            Mode::Tasks => {
                let tasks: Vec<_> = task_facts::tasks(self.services.scan.read(cx))
                    .cloned()
                    .collect();
                task_graph(&tasks, &filter)
            }
        }
    }

    pub(super) fn rebuild(&mut self, cx: &mut Context<Self>) {
        self.stale = false;
        self.load_positions(cx);
        self.builds += 1;
        let data = self.build(cx);
        let reset = std::mem::take(&mut self.reset);
        if !reset && data == *self.data {
            // Pode ter mudado só a nota em foco.
            cx.notify();
            return;
        }
        let local = self.is_local();
        // O que já está na tela vale mais que o guardado.
        let previous = match_nodes(&self.data, &data);
        let known: Vec<Option<(Spot, bool)>> = data
            .nodes
            .iter()
            .zip(&previous)
            .map(|(node, &old)| {
                old.and_then(|old| Some((*self.positions.get(old)?, self.is_pinned(old))))
                    .or_else(|| {
                        let saved = std::iter::once(&node.key)
                            .chain(&node.alt)
                            .find_map(|key| self.saved.nodes.get(key))
                            .filter(|_| !local)?;
                        Some(([saved.x, saved.y], saved.pinned))
                    })
                    .filter(|&(_, pinned)| pinned || !reset)
            })
            .collect();
        let heat = if self.is_settled() { 0. } else { self.alpha };
        let changed = rewired(&self.data, &data, &previous);
        let edges: Vec<(usize, usize)> = data
            .edges
            .iter()
            .map(|edge| (edge.from as usize, edge.to as usize))
            .collect();
        let groups: Vec<u32> = match self.mode {
            Mode::Notes if self.color_by == ColorBy::None => Vec::new(),
            _ => data.nodes.iter().map(|node| node.group).collect(),
        };
        let regroup = std::mem::take(&mut self.regroup);
        let mut initial: Vec<Option<Spot>> = known.iter().map(|k| k.map(|(p, _)| p)).collect();
        // Os cartões novos entram no arranjo em colunas, sem cobrir os que
        // já têm lugar.
        if self.mode == Mode::Tasks {
            let columns = layered(&data);
            let mut taken: Vec<Spot> = initial.iter().flatten().copied().collect();
            for (spot, column) in initial.iter_mut().zip(columns) {
                if spot.is_none() {
                    let free = free_spot(column, &taken);
                    taken.push(free);
                    *spot = Some(free);
                }
            }
        }
        // Notas bem afastadas, para os rótulos caberem a 100%.
        let params = Params {
            repulsion: 400.,
            link_distance: 110.,
            ..Params::default()
        };
        let mut layout = Layout::new(data.nodes.len(), &edges, &groups, &initial, params);
        // Um layout em curso continua no novo, e uma ligação nova move os nós.
        layout.reheat(if reset { 1. } else { heat });
        if changed || regroup {
            layout.reheat(0.3);
        }
        self.alpha = layout.alpha();
        let pinned: Vec<bool> = known
            .iter()
            .map(|k| k.is_some_and(|(_, pin)| pin))
            .collect();
        for (i, k) in known.iter().enumerate() {
            if let Some((p, true)) = k {
                layout.pin(i, *p);
            }
        }
        self.positions = Arc::new(layout.positions().to_vec());
        self.pinned = pinned;
        self.data = Arc::new(data);
        self.hover = None;
        self.drag = None;
        self.preview = None;
        self.menu_target = None;
        self.commands.clear();
        self.generation += 1;
        self.running = None;
        self.layout = Some(layout);
        self.revision += 1;
        self.run_layout(cx);
    }

    pub(super) fn run_layout(&mut self, cx: &mut Context<Self>) {
        if self.running.is_some() {
            return;
        }
        let Some(mut layout) = self.layout.take() else {
            return;
        };
        let commanded = !self.commands.is_empty();
        for (node, command) in self.commands.drain(..) {
            match command {
                Command::Hold(spot) => {
                    layout.pin(node, spot);
                    layout.reheat(0.1);
                }
                Command::Release => {
                    layout.unpin(node);
                    layout.reheat(0.3);
                }
                Command::Drop(alpha) => {
                    layout.unpin(node);
                    layout.set_alpha(alpha);
                }
            }
        }
        // Os cartões ficam onde estão: só o arrasto os move.
        if self.mode == Mode::Tasks {
            layout.set_alpha(0.);
        }
        if layout.settled() {
            self.alpha = layout.alpha();
            let positions = layout.positions().to_vec();
            self.layout = Some(layout);
            // Parou com um ponto fora de onde a tela o mostra.
            if commanded {
                self.positions = Arc::new(positions);
                self.revision += 1;
                self.save_positions(cx);
                cx.notify();
            }
            return;
        }
        let generation = self.generation;
        self.running = Some(cx.spawn(async move |this, cx| {
            let layout = cx
                .background_spawn(async move {
                    let start = Instant::now();
                    while layout.step() && start.elapsed() < CHUNK {}
                    layout
                })
                .await;
            this.update(cx, |this, cx| this.advanced(generation, layout, cx))
                .ok();
        }));
    }

    pub(super) fn advanced(&mut self, generation: u64, layout: Layout, cx: &mut Context<Self>) {
        if generation != self.generation {
            return;
        }
        self.running = None;
        self.alpha = layout.alpha();
        let mut positions = layout.positions().to_vec();
        // O ponto que está na mão fica onde o ponteiro o pôs.
        if let Some(Drag::Node {
            node,
            moved: true,
            link: false,
            ..
        }) = self.drag
            && let (Some(spot), Some(held)) = (positions.get_mut(node), self.positions.get(node))
        {
            *spot = *held;
        }
        self.positions = Arc::new(positions);
        self.revision += 1;
        let settled = layout.settled() && self.commands.is_empty();
        self.layout = Some(layout);
        if settled {
            self.save_positions(cx);
        } else {
            self.run_layout(cx);
        }
        cx.notify();
    }

    pub(super) fn command(&mut self, node: usize, command: Command, cx: &mut Context<Self>) {
        self.commands.push((node, command));
        self.run_layout(cx);
        cx.notify();
    }

    /// Prende o nó onde está, ou o solta. Pelo menu do botão direito.
    pub(super) fn set_pinned(&mut self, node: usize, pinned: bool, cx: &mut Context<Self>) {
        let Some(&spot) = self.positions.get(node) else {
            return;
        };
        if let Some(flag) = self.pinned.get_mut(node) {
            *flag = pinned;
        }
        let command = if pinned {
            Command::Hold(spot)
        } else {
            Command::Release
        };
        self.command(node, command, cx);
        self.save_positions(cx);
    }

    /// Põe o nó arrastado sob o ponteiro.
    pub(super) fn place(&mut self, node: usize, at: [f32; 2], cx: &mut Context<Self>) -> Spot {
        let spot = self.camera.to_world(at, self.size());
        let mut positions = (*self.positions).clone();
        if let Some(p) = positions.get_mut(node) {
            *p = spot;
        }
        self.positions = Arc::new(positions);
        self.revision += 1;
        self.command(node, Command::Hold(spot), cx);
        spot
    }

    pub(super) fn release_all(&mut self, cx: &mut Context<Self>) {
        for node in 0..self.pinned.len() {
            if self.pinned[node] {
                self.pinned[node] = false;
                self.commands.push((node, Command::Release));
            }
        }
        self.run_layout(cx);
        self.save_positions(cx);
        cx.notify();
    }

    /// Desenha o grafo de novo. Os pontos presos ficam onde estão.
    pub(super) fn reorganize(&mut self, cx: &mut Context<Self>) {
        for (i, node) in self.data.nodes.iter().enumerate() {
            if !self.pinned.get(i).copied().unwrap_or(false) {
                self.saved.nodes.remove(&node.key);
            }
        }
        self.reset = true;
        self.refilter(cx);
    }
}
