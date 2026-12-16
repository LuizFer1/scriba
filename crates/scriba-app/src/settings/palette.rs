//! Fixados e recentes da paleta de comandos (global, não por vault).

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::lenient;

/// Quantos comandos recentes a paleta lembra.
pub const MAX_RECENT_COMMANDS: usize = 10;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaletteMemory {
    #[serde(deserialize_with = "lenient")]
    pub pinned: Vec<String>,
    /// Do mais recente ao mais antigo.
    #[serde(deserialize_with = "lenient")]
    pub recent: Vec<String>,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl PaletteMemory {
    /// Põe `id` no topo dos recentes, sem repetir.
    pub fn remember(&mut self, id: &str) {
        self.recent.retain(|recent| recent != id);
        self.recent.insert(0, id.to_owned());
        self.recent.truncate(MAX_RECENT_COMMANDS);
    }

    pub fn toggle_pin(&mut self, id: &str) {
        match self.pinned.iter().position(|pinned| pinned == id) {
            Some(at) => {
                self.pinned.remove(at);
            }
            None => self.pinned.push(id.to_owned()),
        }
    }

    /// Ordem da paleta sem consulta: fixados, recentes (sem os fixados) e o
    /// resto, na ordem de `all_ids`. Ids que não existem mais são ignorados.
    pub fn empty_query_order<'a>(
        &'a self,
        all_ids: &[&'a str],
    ) -> (Vec<&'a str>, Vec<&'a str>, Vec<&'a str>) {
        let known = |id: &&str| all_ids.contains(id);
        let pinned: Vec<&str> = self
            .pinned
            .iter()
            .map(String::as_str)
            .filter(known)
            .collect();
        let recent: Vec<&str> = self
            .recent
            .iter()
            .map(String::as_str)
            .filter(known)
            .filter(|id| !pinned.contains(id))
            .collect();
        let rest = all_ids
            .iter()
            .copied()
            .filter(|id| !pinned.contains(id) && !recent.contains(id))
            .collect();
        (pinned, recent, rest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn memory(pinned: &[&str], recent: &[&str]) -> PaletteMemory {
        PaletteMemory {
            pinned: pinned.iter().map(|id| (*id).to_owned()).collect(),
            recent: recent.iter().map(|id| (*id).to_owned()).collect(),
            ..PaletteMemory::default()
        }
    }

    #[test]
    fn empty_query_orders_pinned_recent_rest() {
        let memory = memory(&["c"], &["b", "a"]);
        let (pinned, recent, rest) = memory.empty_query_order(&["a", "b", "c", "d", "e"]);
        assert_eq!(
            (pinned, recent, rest),
            (vec!["c"], vec!["b", "a"], vec!["d", "e"])
        );
    }

    #[test]
    fn recent_has_no_repeats_and_is_capped() {
        let mut memory = PaletteMemory::default();
        for n in 0..15 {
            memory.remember(&format!("cmd{n}"));
        }
        memory.remember("cmd10");
        assert_eq!(memory.recent.len(), MAX_RECENT_COMMANDS);
        assert_eq!(memory.recent[0], "cmd10");
        assert_eq!(memory.recent.iter().filter(|id| *id == "cmd10").count(), 1);
    }

    #[test]
    fn unknown_ids_are_ignored() {
        let memory = memory(&["gone"], &["gone", "a"]);
        let (pinned, recent, rest) = memory.empty_query_order(&["a", "b"]);
        assert_eq!((pinned, recent, rest), (vec![], vec!["a"], vec!["b"]));
    }

    #[test]
    fn pinned_leaves_recent() {
        let mut memory = memory(&[], &["a", "b"]);
        memory.toggle_pin("a");
        let (pinned, recent, _) = memory.empty_query_order(&["a", "b"]);
        assert_eq!((pinned, recent), (vec!["a"], vec!["b"]));
        memory.toggle_pin("a");
        assert!(memory.pinned.is_empty());
    }

    #[test]
    fn json_round_trip_keeps_unknown_keys() {
        let json = r#"{"pinned":["a"],"recent":["b"],"future":{"x":1}}"#;
        let memory: PaletteMemory = serde_json::from_str(json).unwrap();
        assert_eq!(memory.pinned, ["a"]);
        let back: Value = serde_json::to_value(&memory).unwrap();
        assert_eq!(back, serde_json::from_str::<Value>(json).unwrap());
    }

    #[test]
    fn wrong_types_fall_back_to_default() {
        let memory: PaletteMemory = serde_json::from_str(r#"{"pinned":3,"recent":"x"}"#).unwrap();
        assert_eq!(memory, PaletteMemory::default());
    }
}
