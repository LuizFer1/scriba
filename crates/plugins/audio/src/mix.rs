//! O som do computador numa reunião: o que toca numa saída, ou em todas elas
//! somado, no compasso do microfone.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use crate::input::{Device, Input, InputError};
use crate::mono::Mono;
use crate::sources::{RATE, Source};

/// No lugar do identificador de uma saída, todas as do computador.
pub const ALL_OUTPUTS: &str = "all";

/// O atraso com que o som do computador é gravado: um pedaço que demore menos
/// que isto não abre um buraco na fala.
const SLACK: usize = RATE as usize / 20;
/// O mais que ele pode atrasar. Os relógios dos aparelhos não são iguais: o que
/// passar disto, umas poucas amostras de cada vez, é descartado.
const LIMIT: usize = RATE as usize / 5;
/// Ouvindo todas, de quanto em quanto som se procura uma saída nova.
const SEARCH: usize = 5 * RATE as usize;

pub(crate) struct Mix {
    input: Arc<dyn Input>,
    heard: Vec<Output>,
    /// Ouvindo todas, quantas amostras faltam até a próxima procura.
    search: Option<usize>,
}

impl Mix {
    pub(crate) fn open(source: &Source) -> Result<Self, InputError> {
        let mut mix = Self {
            input: source.input.clone(),
            heard: Vec::new(),
            search: None,
        };
        if source.device.as_deref() == Some(ALL_OUTPUTS) {
            let failed = mix.search();
            if mix.heard.is_empty() {
                return Err(failed.unwrap_or(InputError::NoDevice));
            }
        } else {
            let sound = Mono::new(source.open()?, RATE)?;
            // Sozinha, ninguém pergunta qual ela é.
            mix.heard.push(Output::new(String::new(), sound));
        }
        Ok(mix)
    }

    /// Troca a saída que se ouve por todas. Sem nenhuma que abra, [`Self::lost`].
    pub(crate) fn hear_all(&mut self) {
        if self.search.is_none() {
            self.heard.clear();
            self.search();
        }
    }

    /// Não sobrou nenhuma.
    pub(crate) fn lost(&self) -> bool {
        self.heard.iter().all(|output| output.lost)
    }

    /// `own`, do microfone, com o mesmo tanto de som do computador ao lado.
    pub(crate) fn beside(&mut self, own: &[f32]) -> Vec<f32> {
        for output in &mut self.heard {
            output.fetch(own.len());
        }
        let mut next = || -> f32 { self.heard.iter_mut().map(Output::next).sum() };
        let both = own.iter().flat_map(|own| [*own, next()]).collect();
        self.heard.iter_mut().for_each(Output::keep_up);
        // De uma que sumiu, o que já tinha chegado ainda é gravado.
        self.heard
            .retain(|output| !output.lost || !output.held.is_empty());
        // Por último: abrir uma saída demora, e o que toca enquanto isso espera
        // na fila, como o microfone.
        if let Some(wait) = &mut self.search {
            *wait = wait.saturating_sub(own.len());
            if *wait == 0 {
                self.search();
            }
        }
        both
    }

    /// Abre as saídas que ainda não se ouvem; devolve a última falha.
    fn search(&mut self) -> Option<InputError> {
        self.search = Some(SEARCH);
        let mut failed = None;
        for Device { id, .. } in self.input.devices() {
            if self.heard.iter().any(|output| output.id == id) {
                continue;
            }
            let opened = self.input.open(Some(&id));
            match opened.and_then(|stream| Mono::new(stream, RATE)) {
                Ok(sound) => self.heard.push(Output::new(id, sound)),
                Err(error) => failed = Some(error),
            }
        }
        failed
    }
}

/// Uma saída, com o relógio dela.
struct Output {
    id: String,
    sound: Mono,
    /// O que já chegou e ainda não foi gravado.
    held: VecDeque<f32>,
    /// Silêncio a gravar antes do que está em `held`.
    delay: usize,
    lost: bool,
}

impl Output {
    fn new(id: String, sound: Mono) -> Self {
        Self {
            id,
            sound,
            held: VecDeque::new(),
            delay: 0,
            lost: false,
        }
    }

    /// Junta a `held` tudo o que chegou, para gravar ao lado de `own` amostras.
    fn fetch(&mut self, own: usize) {
        let silent = self.held.is_empty();
        while !self.lost {
            match self.sound.read(Duration::ZERO) {
                Ok(more) if more.is_empty() => break,
                Ok(more) => self.held.extend(more),
                Err(_) => self.lost = true,
            }
        }
        if silent && !self.held.is_empty() {
            // Voltou a tocar. O último que chegou é de agora, como o último do
            // microfone.
            self.delay = (own + SLACK).saturating_sub(self.held.len());
        }
    }

    fn next(&mut self) -> f32 {
        if self.delay > 0 {
            self.delay -= 1;
            return 0.;
        }
        self.held.pop_front().unwrap_or_default()
    }

    fn keep_up(&mut self) {
        let excess = self.held.len().saturating_sub(LIMIT);
        self.held.drain(..excess);
    }
}
