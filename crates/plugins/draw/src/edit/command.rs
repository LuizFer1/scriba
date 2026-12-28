//! Os comandos sobre a escolha, dos atalhos e do painel.

use super::group::Align;
use super::order::Layering;
use super::{Changes, Editor};

/// Quanto a cópia de Ctrl+D fica adiante do original.
const COPY_OFFSET: f64 = 10.;

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum Command {
    Layer(Layering),
    Group,
    Ungroup,
    #[default]
    Duplicate,
    Lock,
    Align(Align),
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

    /// Nada acontece no meio de um gesto.
    pub fn run(&mut self, command: Command) -> Changes {
        if self.busy() {
            return Changes::default();
        }
        let changes = match command {
            Command::Undo => return self.undo(true),
            Command::Redo => return self.undo(false),
            Command::Layer(to) => self.layer(to),
            Command::Group => self.group(),
            Command::Ungroup => self.ungroup(),
            Command::Duplicate => self.duplicate([COPY_OFFSET; 2]),
            Command::Lock => self.lock(),
            Command::Align(to) => self.align(to),
        };
        self.recorded(changes)
    }
}
