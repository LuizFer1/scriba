//! Os gestos do quadro, sem janela: uma máquina de estados que escolhe, move,
//! redimensiona, gira, cria, apaga e escreve nos elementos da cena. Os pontos são da cena; o
//! zoom só diz o tamanho das folgas, que são na tela.

mod binding;
mod clipboard;
mod command;
mod create;
mod duplicate;
mod eraser;
mod group;
mod history;
mod hit;
mod index;
mod order;
mod outline;
mod select;
mod style;
mod text;
mod transform;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::paint::Rect;
use crate::scene::{Element, Kind, Scene, Stamp};
pub(crate) use clipboard::Source;
pub(crate) use command::Command;
use create::Creation;
pub(crate) use create::Tool;
use eraser::Erasing;
pub(crate) use group::Align;
use history::History;
pub(crate) use hit::{PAD, Quad};
pub(crate) use order::Layering;
pub(crate) use style::{Prop, number};
pub(crate) use text::{Typing, room, side};
pub(crate) use transform::Grip;

pub(crate) type Point = [f64; 2];

/// Quanto o ponteiro treme, em pixels de tela, sem virar arrasto.
const DRAG_SLOP: f64 = 3.;
/// Quanto uma seta do teclado anda, sem e com Shift.
const NUDGE: [f64; 2] = [1., 5.];

#[derive(Debug, Clone, Copy)]
pub(crate) enum Event {
    /// O botão desceu; `clicks` é 2 no duplo clique.
    Down {
        at: Point,
        zoom: f64,
        clicks: usize,
    },
    Move {
        at: Point,
    },
    Up,
    /// Esc.
    Cancel,
    /// Termina a linha ponto a ponto.
    Finish,
    /// Enter: termina a linha ou escreve no escolhido.
    Enter,
    /// Uma seta do teclado, com um passo de 1 na direção dela.
    Nudge {
        by: Point,
    },
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Modifiers {
    /// Soma à escolha, mantém a proporção, gira de 15 em 15 graus.
    pub shift: bool,
    /// Redimensiona pelo centro.
    pub alt: bool,
    /// Ctrl: a ponta da seta não se prende.
    pub ctrl: bool,
}

/// O que um evento mudou na cena.
#[derive(Debug, Default)]
pub(crate) struct Changes {
    /// Os elementos mudados, pelo lugar na cena, em ordem.
    pub elements: Vec<usize>,
    /// Todos só andaram, este tanto.
    pub shift: Option<Point>,
    /// Os de `elements` que não só andaram, como uma seta presa, em ordem.
    pub reshaped: Vec<usize>,
    /// A seta que o gesto acabado levou sozinha por uma alça.
    pub pulled: Option<usize>,
    /// A cena mudou de ordem: em cada lugar, o lugar de onde o elemento veio.
    pub order: Option<Vec<usize>>,
    /// Um gesto acabou e a cena ficou diferente: é hora de gravar.
    pub done: bool,
}

#[derive(Clone)]
enum State {
    Idle,
    /// O laço, do primeiro canto ao ponteiro, e o que já estava escolhido.
    Lasso {
        from: Point,
        to: Point,
        kept: BTreeSet<usize>,
    },
    Drag(Drag),
    Create(Creation),
    /// Uma linha ponto a ponto, pelo lugar dela na cena.
    Points(usize),
    Erase(Erasing),
    /// O botão desceu onde vai se escrever: o campo abre quando ele soltar.
    Write(Box<Typing>),
}

/// Um arrasto sobre a escolha.
#[derive(Clone)]
struct Drag {
    grip: Grip,
    from: Point,
    /// Até esta distância o ponteiro ainda não arrastou.
    slop: f64,
    started: bool,
    /// Os elementos do gesto como estavam.
    before: Vec<(usize, Element)>,
    /// A caixa da escolha ao começar.
    quad: Quad,
    /// O elemento escolhido, se é um só: ele manda nos que o seguem.
    single: Option<usize>,
    /// Quanto já andou.
    moved: Point,
    /// A escolha se soltar sem arrastar.
    click: Option<BTreeSet<usize>>,
    /// Arrasta cópias (Alt): quantos elementos havia e a escolha de antes.
    copied: Option<(usize, BTreeSet<usize>)>,
}

#[derive(Clone)]
pub(crate) struct Editor {
    scene: Scene,
    selected: BTreeSet<usize>,
    /// O grupo em que o duplo clique entrou.
    entered: Option<String>,
    state: State,
    /// O texto com o campo aberto.
    typing: Option<Typing>,
    tool: Tool,
    keeps_tool: bool,
    /// O último estilo escolhido, para o próximo elemento.
    style: BTreeMap<Prop, Value>,
    /// De onde saem os ids e as sementes dos elementos novos.
    clock: Stamp,
    made: u64,
    history: History,
    /// O zoom do último clique e se Ctrl está apertado: o que prende uma seta.
    zoom: f64,
    loose: bool,
}

impl Editor {
    pub fn new(scene: Scene) -> Self {
        Self {
            history: History::new(&scene),
            scene,
            selected: BTreeSet::new(),
            entered: None,
            state: State::Idle,
            typing: None,
            tool: Tool::Select,
            keeps_tool: false,
            style: BTreeMap::new(),
            clock: Stamp {
                updated: 0,
                nonce: 0,
            },
            made: 0,
            zoom: 1.,
            loose: false,
        }
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Há um gesto em curso.
    pub fn busy(&self) -> bool {
        !matches!(self.state, State::Idle)
    }

    /// A cena como fica se o gesto em curso acabar agora. Ele continua.
    pub fn settled(&self) -> Scene {
        let mut ended = self.clone();
        let end = if self.by_points() {
            Event::Finish
        } else {
            Event::Up
        };
        let modifiers = Modifiers {
            ctrl: self.loose,
            ..Modifiers::default()
        };
        ended.pointer(end, modifiers);
        ended.scene
    }

    pub fn selected(&self) -> impl Iterator<Item = &Element> {
        let elements = &self.scene.elements;
        self.selected.iter().filter_map(|&ix| elements.get(ix))
    }

    /// A caixa da escolha: a do elemento, girada com ele, ou a que envolve
    /// todos.
    pub fn quad(&self) -> Option<Quad> {
        match self.selected.len() {
            1 => self.selected().next().map(Quad::of),
            _ => Quad::around(self.selected()),
        }
    }

    /// As alças da escolha e onde ficam na cena.
    pub fn grips(&self, zoom: f64) -> Vec<(Grip, Point)> {
        if self.has_locked() {
            return Vec::new();
        }
        // O Excalidraw não gira molduras.
        let turns = self.selected().all(|one| one.kind != Kind::Frame);
        self.quad()
            .map_or_else(Vec::new, |quad| hit::grips(&quad, zoom, turns))
    }

    pub fn lasso(&self) -> Option<Rect> {
        match self.state {
            State::Lasso { from, to, .. } => Some(select::between(from, to)),
            _ => None,
        }
    }

    /// Depois de ler a cena de novo, escolhe os mesmos elementos, pelo id. Se o
    /// texto é o que o quadro escreveu (`same_text`), o desfazer continua.
    pub fn keep(&mut self, old: &Editor, same_text: bool) {
        if same_text {
            self.history = History::carried(&old.history, &self.scene);
            self.keep_files(&old.scene);
        }
        let ids: BTreeSet<&str> = old.selected().map(|one| one.id.as_str()).collect();
        let elements = self.scene.elements.iter().enumerate();
        self.selected = elements
            .filter(|(_, one)| select::pickable(one) && ids.contains(one.id.as_str()))
            .map(|(ix, _)| ix)
            .collect();
        self.entered.clone_from(&old.entered);
        self.typing.clone_from(&old.typing);
        (self.tool, self.keeps_tool) = (old.tool, old.keeps_tool);
        (self.clock, self.made) = (old.clock, old.made);
        self.style.clone_from(&old.style);
    }

    pub fn pointer(&mut self, event: Event, modifiers: Modifiers) -> Changes {
        if let Event::Down { zoom, .. } = event {
            self.zoom = zoom;
        }
        if matches!(event, Event::Down { .. } | Event::Move { .. } | Event::Up) {
            self.loose = modifiers.ctrl;
        }
        let changes = self.handle(event, modifiers);
        self.recorded(changes)
    }

    fn handle(&mut self, event: Event, modifiers: Modifiers) -> Changes {
        match event {
            Event::Down { at, zoom, clicks } => self.down(at, zoom, clicks, modifiers),
            Event::Move { at } => match self.state {
                State::Create(_) | State::Points(_) => self.create_to(at, modifiers),
                State::Erase(_) => self.erase_to(at, modifiers),
                _ => self.drag_to(at, modifiers),
            },
            Event::Up => match self.state {
                State::Create(_) => self.release_creation(),
                State::Erase(_) => self.stop_erasing(true),
                // O botão solto não mexe na linha ponto a ponto.
                State::Points(_) => Changes::default(),
                State::Write(_) => {
                    if let State::Write(typing) = std::mem::replace(&mut self.state, State::Idle) {
                        self.open_field(*typing);
                    }
                    Changes::default()
                }
                _ => self.release(),
            },
            Event::Cancel => self.cancel(),
            Event::Finish => self.finish(),
            Event::Enter => self.enter(),
            Event::Nudge { by } => self.nudge(by, modifiers),
        }
    }

    fn down(&mut self, at: Point, zoom: f64, clicks: usize, modifiers: Modifiers) -> Changes {
        match self.state {
            State::Idle => match self.tool {
                Tool::Select => {
                    let entered = self.entered.clone();
                    self.press(at, zoom, clicks, modifiers);
                    // O duplo clique que entra num grupo não escreve.
                    if clicks == 2 && !modifiers.shift && entered == self.entered {
                        self.write_on_release(at, zoom);
                    }
                }
                Tool::Text => self.write_on_release(at, zoom),
                Tool::Eraser => return self.start_erasing(at, zoom, modifiers),
                tool if tool.draws() => {
                    self.state = State::Create(Creation {
                        from: at,
                        zoom,
                        ix: None,
                    });
                }
                _ => {}
            },
            State::Points(_) => return self.add_point(at, zoom, clicks, modifiers),
            _ => {}
        }
        Changes::default()
    }

    fn press(&mut self, at: Point, zoom: f64, clicks: usize, modifiers: Modifiers) {
        let grips = self.grips(zoom);
        let grabbed = self
            .quad()
            .and_then(|quad| hit::grabbed(&quad, &grips, at, zoom));
        if let Some(grip) = grabbed {
            return self.start(grip, at, zoom, None);
        }
        let Some(ix) = select::topmost(&self.scene, at, zoom) else {
            return self.press_empty(at, zoom, modifiers);
        };
        self.follow_group(ix, clicks);
        let unit = select::unit(&self.scene, ix, self.entered.as_deref());
        let mut click = None;
        match (modifiers.shift, unit.is_subset(&self.selected)) {
            (true, true) => return self.selected.retain(|ix| !unit.contains(ix)),
            (true, false) => self.selected.extend(unit),
            // Arrasta a escolha toda; um clique fica só com este.
            (false, true) => click = Some(unit),
            (false, false) => self.selected = unit,
        }
        self.start(Grip::Move, at, zoom, click);
    }

    /// Um clique onde não há elemento: dentro da caixa da escolha ela é
    /// arrastada; fora, começa o laço.
    fn press_empty(&mut self, at: Point, zoom: f64, modifiers: Modifiers) {
        let quad = self.quad().filter(|_| !self.has_locked());
        let inside = quad.is_some_and(|quad| quad.holds(at, zoom));
        if inside && !modifiers.shift {
            return self.start(Grip::Move, at, zoom, Some(BTreeSet::new()));
        }
        if !modifiers.shift {
            self.selected.clear();
            self.entered = None;
        }
        self.state = State::Lasso {
            from: at,
            to: at,
            kept: self.selected.clone(),
        };
    }

    /// Sai do grupo em que se entrou se o clique foi fora dele; o duplo clique
    /// entra um nível.
    fn follow_group(&mut self, ix: usize, clicks: usize) {
        let Some(element) = self.scene.elements.get(ix) else {
            return;
        };
        let inside = |group: &String| element.group_ids.contains(group);
        if !self.entered.as_ref().is_some_and(inside) {
            self.entered = None;
        }
        if clicks == 2
            && let Some(group) = select::group_of(element, self.entered.as_deref())
        {
            self.entered = Some(group.to_owned());
            self.selected.clear();
        }
    }

    fn start(&mut self, grip: Grip, at: Point, zoom: f64, click: Option<BTreeSet<usize>>) {
        let Some(quad) = self.quad().filter(|_| !self.has_locked()) else {
            return;
        };
        let moving = matches!(grip, Grip::Move);
        let followers = select::followers(&self.scene, &self.selected, moving);
        let before = followers
            .into_iter()
            .filter_map(|ix| Some((ix, self.scene.elements.get(ix)?.clone())))
            .collect();
        let single = self.selected.first().filter(|_| self.selected.len() == 1);
        self.state = State::Drag(Drag {
            grip,
            from: at,
            slop: DRAG_SLOP / zoom,
            started: false,
            before,
            quad,
            single: single.copied(),
            moved: [0., 0.],
            click,
            copied: None,
        });
    }

    /// Com Alt, o arrasto que começa leva cópias e deixa os originais.
    fn drag_copies(&mut self) -> Option<Vec<usize>> {
        let State::Drag(mut drag) = std::mem::replace(&mut self.state, State::Idle) else {
            return None;
        };
        let had = (self.scene.elements.len(), self.selected.clone());
        let added = self.duplicate([0., 0.]).elements;
        let elements = &self.scene.elements;
        drag.before = added
            .iter()
            .filter_map(|&ix| Some((ix, elements.get(ix)?.clone())))
            .collect();
        drag.single = self
            .selected
            .first()
            .copied()
            .filter(|_| drag.single.is_some());
        drag.copied = Some(had);
        self.state = State::Drag(drag);
        Some(added)
    }

    fn drag_to(&mut self, at: Point, modifiers: Modifiers) -> Changes {
        let starts = matches!(&self.state, State::Drag(drag)
            if drag.grip == Grip::Move && !drag.started
                && (at[0] - drag.from[0]).hypot(at[1] - drag.from[1]) > drag.slop);
        let copies = (starts && modifiers.alt)
            .then(|| self.drag_copies())
            .flatten();
        match &mut self.state {
            State::Lasso { from, to, kept } => {
                *to = at;
                let rect = select::between(*from, at);
                let caught = select::inside(&self.scene, rect, self.entered.as_deref());
                self.selected = kept.union(&caught).copied().collect();
                Changes::default()
            }
            State::Drag(drag) => {
                let away = (at[0] - drag.from[0]).hypot(at[1] - drag.from[1]);
                drag.started |= away > drag.slop;
                if !drag.started {
                    return Changes::default();
                }
                let shift = transform::apply(drag, &mut self.scene.elements, at, modifiers);
                if let Grip::Size(side) = drag.grip {
                    transform::rewrap(drag, side, &mut self.scene.elements, modifiers);
                }
                Changes {
                    elements: drag.before.iter().map(|(ix, _)| *ix).collect(),
                    // As cópias novas ganham imagem onde já estão.
                    shift: shift.filter(|_| copies.is_none()),
                    ..Changes::default()
                }
            }
            _ => Changes::default(),
        }
    }

    fn release(&mut self) -> Changes {
        let State::Drag(drag) = std::mem::replace(&mut self.state, State::Idle) else {
            return Changes::default();
        };
        if !drag.started {
            if let Some(click) = drag.click {
                // Um clique no vazio sai também do grupo.
                if click.is_empty() {
                    self.entered = None;
                }
                self.selected = click;
            }
            return Changes::default();
        }
        let changed =
            |(ix, before): &(usize, Element)| self.scene.elements.get(*ix) != Some(before);
        let done = drag.copied.is_some() || drag.before.iter().any(changed);
        Changes {
            done,
            pulled: binding::pulled(&drag, &self.scene.elements).filter(|_| done),
            ..Changes::default()
        }
    }

    /// Desfaz o gesto em curso; sem gesto, solta a escolha.
    fn cancel(&mut self) -> Changes {
        let mut changes = Changes::default();
        match std::mem::replace(&mut self.state, State::Idle) {
            State::Idle => {
                self.tool = Tool::Select;
                self.selected.clear();
                self.entered = None;
            }
            State::Lasso { kept, .. } => self.selected = kept,
            State::Drag(Drag {
                copied: Some((length, selected)),
                before,
                ..
            }) => {
                self.scene.elements.truncate(length);
                self.selected = selected;
                changes.elements = before.into_iter().map(|(ix, _)| ix).collect();
            }
            // Sem arrasto nada mudou.
            State::Drag(drag) if drag.started => {
                for (ix, before) in drag.before {
                    if let Some(element) = self.scene.elements.get_mut(ix) {
                        *element = before;
                        changes.elements.push(ix);
                    }
                }
            }
            State::Drag(_) | State::Write(_) => {}
            State::Create(Creation { ix, .. }) => {
                if let Some(ix) = ix {
                    return self.discard(ix);
                }
            }
            State::Points(ix) => return self.discard(ix),
            state @ State::Erase(_) => {
                self.state = state;
                return self.stop_erasing(false);
            }
        }
        changes
    }

    fn nudge(&mut self, by: Point, modifiers: Modifiers) -> Changes {
        if self.busy() || self.selected.is_empty() || self.has_locked() {
            return Changes::default();
        }
        let step = NUDGE[usize::from(modifiers.shift)];
        let by = [by[0] * step, by[1] * step];
        let elements: Vec<usize> = select::followers(&self.scene, &self.selected, true)
            .into_iter()
            .collect();
        for &ix in &elements {
            if let Some(element) = self.scene.elements.get_mut(ix) {
                *element = transform::moved(element, by);
            }
        }
        Changes {
            elements,
            shift: Some(by),
            done: true,
            ..Changes::default()
        }
    }
}
