//! As dobras guardadas por nota na sessão do vault (Decisão 6).

use std::fmt;

use serde::de::{Deserializer, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value;

/// Quantas notas têm as dobras lembradas.
pub const MAX_FOLDED_NOTES: usize = 200;

/// Linhas dobradas por nota, da usada há mais tempo à mais recente: a ordem do
/// mapa é a recência, e por isso se grava e se lê em ordem (sem passar por um
/// mapa ordenado por chave).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoldedNotes(Vec<(String, Vec<usize>)>);

impl FoldedNotes {
    pub fn get(&self, path: &str) -> &[usize] {
        self.0
            .iter()
            .find(|(note, _)| note == path)
            .map_or(&[], |(_, lines)| lines)
    }

    /// Guarda as linhas de `path` como as mais recentes; sem linhas, esquece a nota.
    pub fn remember(&mut self, path: &str, lines: Vec<usize>) {
        self.0.retain(|(note, _)| note != path);
        if !lines.is_empty() {
            self.0.push((path.to_owned(), lines));
        }
        let excess = self.0.len().saturating_sub(MAX_FOLDED_NOTES);
        self.0.drain(..excess);
    }

    /// `old` (nota ou pasta) agora é `new`; `None` foi apagada.
    pub fn retarget(&mut self, old: &str, new: Option<&str>) {
        let inside = format!("{old}/");
        if let Some(new) = new {
            let under = format!("{new}/");
            self.0
                .retain(|(note, _)| note != new && !note.starts_with(&under));
        }
        self.0.retain_mut(|(note, _)| {
            if note != old && !note.starts_with(&inside) {
                return true;
            }
            let Some(new) = new else { return false };
            *note = format!("{new}{}", &note[old.len()..]);
            true
        });
    }
}

impl Serialize for FoldedNotes {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_map(self.0.iter().map(|(note, lines)| (note, lines)))
    }
}

impl<'de> Deserialize<'de> for FoldedNotes {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct InOrder;
        impl<'de> Visitor<'de> for InOrder {
            type Value = FoldedNotes;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a map from note to folded lines")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<FoldedNotes, A::Error> {
                let mut notes = FoldedNotes::default();
                while let Some((path, value)) = map.next_entry::<String, Value>()? {
                    // Linhas de tipo errado valem como nenhuma.
                    let lines = serde_json::from_value(value).unwrap_or_default();
                    notes.remember(&path, lines);
                }
                Ok(notes)
            }
        }
        deserializer.deserialize_map(InOrder)
    }
}

/// Um valor que não é um mapa volta a vazio sem descartar a sessão.
pub(super) fn lenient_folds<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<FoldedNotes, D::Error> {
    // O `untagged` guarda o mapa em ordem, ao contrário de um `Value`.
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Shape {
        Map(FoldedNotes),
        Other(IgnoredAny),
    }
    Ok(match Shape::deserialize(deserializer)? {
        Shape::Map(notes) => notes,
        Shape::Other(_) => FoldedNotes::default(),
    })
}
