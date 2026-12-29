//! As últimas mensagens de um plugin, para quem o escreve.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use jiff::Zoned;

const LINES: usize = 500;
/// O maior tamanho de uma mensagem, em caracteres.
const LONGEST: usize = 2_000;

#[derive(Clone, Debug, Default)]
pub struct Log(Arc<Mutex<VecDeque<Line>>>);

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: Zoned,
    pub text: String,
}

impl Log {
    pub fn write(&self, text: &str) {
        let line = Line {
            at: Zoned::now(),
            text: text.chars().take(LONGEST).collect(),
        };
        let mut lines = self.lock();
        if lines.len() == LINES {
            lines.pop_front();
        }
        lines.push_back(line);
    }

    /// Da mais antiga para a mais nova.
    pub fn lines(&self) -> Vec<Line> {
        self.lock().iter().cloned().collect()
    }

    fn lock(&self) -> MutexGuard<'_, VecDeque<Line>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
