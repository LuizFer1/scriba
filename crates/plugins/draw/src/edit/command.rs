//! Os comandos sobre a escolha, dos atalhos e do painel.

use super::group::Align;
use super::order::Layering;
use super::{Changes, Editor, Point, select};

/// Quanto a cópia de Ctrl+D fica adiante do original.
const COPY_OFFSET: f64 = 10.;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum Command {
    SelectAll,
    Layer(Layering),
    Group,
    Ungroup,
    #[default]
    Duplicate,
    Lock,
    Align(Align),
    Delete,
    Undo,
    Redo,
}

impl Editor {
    /// Liga o elemento `id`, ou tira o link dele.
    pub fn link(&mut self, id: &str, link: Option<String>) -> Changes {
        if self.busy() {
            return Changes::default();
        }
        let mut elements = self.scene.elements.iter_mut().enumerate();
        let found = elements.find(|(_, one)| one.id == id && !one.is_deleted);
        let Some((ix, element)) = found.filter(|(_, one)| one.link != link) else {
            return Changes::default();
        };
        element.link = link;
        let changes = Changes {
            elements: vec![ix],
            done: true,
            ..Changes::default()
        };
        self.recorded(changes)
    }

    /// Escolhe tudo o que um clique pega.
    fn select_all(&mut self) -> Changes {
        self.entered = None;
        self.selected = select::all(&self.scene);
        Changes::default()
    }

    /// Apaga os escolhidos, com os textos escritos neles. Os presos ficam.
    fn delete(&mut self) -> Changes {
        let gone = select::followers(&self.scene, &self.selected, false);
        if self.has_locked() || gone.is_empty() {
            return Changes::default();
        }
        for &ix in &gone {
            if let Some(element) = self.scene.elements.get_mut(ix) {
                element.is_deleted = true;
            }
        }
        self.selected.clear();
        Changes {
            done: true,
            elements: gone.into_iter().collect(),
            ..Changes::default()
        }
    }

    /// O botão direito em `at`: escolhe o que está ali, a não ser que já esteja
    /// na escolha.
    pub fn pick(&mut self, at: Point, zoom: f64) {
        if self.busy() {
            return;
        }
        if let Some(ix) = select::topmost(&self.scene, at, zoom) {
            let unit = select::unit(&self.scene, ix, self.entered.as_deref());
            if !unit.is_subset(&self.selected) {
                self.selected = unit;
            }
        } else if !self.quad().is_some_and(|quad| quad.holds(at, zoom)) {
            self.selected.clear();
        }
    }

    /// Nada acontece no meio de um gesto.
    pub fn run(&mut self, command: Command) -> Changes {
        if self.busy() {
            return Changes::default();
        }
        let changes = match command {
            Command::Undo => return self.undo(true),
            Command::Redo => return self.undo(false),
            Command::SelectAll => return self.select_all(),
            Command::Layer(to) => self.layer(to),
            Command::Group => self.group(),
            Command::Ungroup => self.ungroup(),
            Command::Duplicate => self.duplicate([COPY_OFFSET; 2]),
            Command::Lock => self.lock(),
            Command::Align(to) => self.align(to),
            Command::Delete => self.delete(),
        };
        self.recorded(changes)
    }
}
