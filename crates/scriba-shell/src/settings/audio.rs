//! O que as notas de áudio guardam.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Até onde o tocador acelera ou atrasa.
pub const SPEED_RANGE: std::ops::RangeInclusive<f32> = 0.75..=2.0;

/// Um aparelho de som fixado.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SoundDevice {
    /// Com ele o aparelho é aberto.
    pub id: String,
    /// O que se mostra, também com o aparelho desligado.
    pub name: String,
}

/// Como o áudio vira texto.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Transcription {
    /// O modelo escolhido. Um que esta versão não conhece fica no arquivo.
    #[serde(
        deserialize_with = "super::lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub model: Option<String>,
    /// A língua falada; sem ela, a do app.
    #[serde(
        deserialize_with = "super::lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub language: Option<String>,
    /// Sem hesitações nem repetições.
    #[serde(deserialize_with = "super::lenient")]
    pub clean: bool,
    /// Separar os participantes de uma reunião. Sem resposta, a primeira
    /// reunião pergunta.
    #[serde(
        deserialize_with = "super::lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub separate: Option<bool>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Transcription {
    fn is_default(&self) -> bool {
        *self == Self::default()
    }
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
    pub microphone: Option<SoundDevice>,
    /// A saída que se ouve ao gravar uma reunião; sem ela, a do sistema.
    #[serde(
        deserialize_with = "super::lenient",
        skip_serializing_if = "Option::is_none"
    )]
    pub output: Option<SoundDevice>,
    #[serde(
        deserialize_with = "super::lenient",
        skip_serializing_if = "Transcription::is_default"
    )]
    pub transcription: Transcription,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for AudioSettings {
    fn default() -> Self {
        Self {
            speed: 1.0,
            microphone: None,
            output: None,
            transcription: Transcription::default(),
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
