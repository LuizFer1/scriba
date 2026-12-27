//! O que as notas de áudio guardam.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Até onde o tocador acelera ou atrasa.
pub const SPEED_RANGE: std::ops::RangeInclusive<f32> = 0.75..=2.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Microphone {
    /// Com ele o microfone é aberto.
    pub id: String,
    /// O que se mostra, também com o aparelho desligado.
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    /// Vale para todos os áudios.
    #[serde(deserialize_with = "lenient_speed")]
    pub speed: f32,
    /// O microfone fixado; sem ele, o do sistema.
    #[serde(
        deserialize_with = "super::lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub microphone: Option<Microphone>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            speed: 1.0,
            microphone: None,
            unknown: Map::new(),
        }
    }
}

fn lenient_speed<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    super::lenient_f32(deserializer, 1.0)
}

impl AudioSettings {
    /// Sem escolha, nada vai para o arquivo.
    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub(super) fn sanitize(&mut self) {
        self.speed = if self.speed.is_finite() {
            self.speed.clamp(*SPEED_RANGE.start(), *SPEED_RANGE.end())
        } else {
            1.0
        };
    }
}
