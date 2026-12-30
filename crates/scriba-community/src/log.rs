//! As últimas mensagens de um plugin, para quem o escreve.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use jiff::Zoned;

const LINES: usize = 500;
/// O maior tamanho de uma mensagem, em caracteres.
const LONGEST: usize = 2_000;

#[derive(Clone, Debug, Default)]
pub struct Log(Arc<Mutex<Written>>);

#[derive(Debug, Default)]
struct Written {
    lines: VecDeque<Line>,
    /// Quantas já houve, com as que saíram.
    total: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub at: Zoned,
    /// Numa linha só, sem caracteres de controle.
    pub text: String,
    /// Se conta um erro.
    pub problem: bool,
}

impl Log {
    pub fn write(&self, text: &str) {
        self.add(text, false);
    }

    pub fn problem(&self, text: &str) {
        self.add(text, true);
    }

    fn add(&self, text: &str, problem: bool) {
        let clean = text.chars().map(|c| if c.is_control() { ' ' } else { c });
        let line = Line {
            at: Zoned::now(),
            text: clean.take(LONGEST).collect(),
            problem,
        };
        self.with(|written| {
            if written.lines.len() == LINES {
                written.lines.pop_front();
            }
            written.lines.push_back(line);
            written.total += 1;
        });
    }

    /// Da mais antiga para a mais nova.
    pub fn lines(&self) -> Vec<Line> {
        self.with(|written| written.lines.iter().cloned().collect())
    }

    /// Quantas mensagens já houve: muda a cada uma.
    pub fn written(&self) -> u64 {
        self.with(|written| written.total)
    }

    fn with<T>(&self, look: impl FnOnce(&mut Written) -> T) -> T {
        look(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
