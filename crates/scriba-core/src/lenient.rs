//! Leitores lenientes: um valor ruim não derruba o arquivo inteiro.

use std::collections::BTreeMap;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// Um valor do tipo errado volta ao padrão sem descartar o resto do arquivo.
pub fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(
    deserializer: D,
) -> Result<T, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

/// Como `lenient`, para um mapa: um valor ruim perde só a sua entrada.
pub fn lenient_map<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    deserializer: D,
) -> Result<BTreeMap<String, T>, D::Error> {
    let Value::Object(entries) = Value::deserialize(deserializer)? else {
        return Ok(BTreeMap::new());
    };
    Ok(entries
        .into_iter()
        .filter_map(|(key, value)| Some((key, serde_json::from_value(value).ok()?)))
        .collect())
}

/// Um booleano que, se não for booleano, vale `true`.
pub fn lenient_true<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(deserializer)?.as_bool().unwrap_or(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Deserialize)]
    struct Sample {
        #[serde(deserialize_with = "lenient")]
        number: u32,
        #[serde(deserialize_with = "lenient_map")]
        map: BTreeMap<String, u32>,
    }

    #[test]
    fn wrong_type_falls_back_to_default() {
        let sample: Sample = serde_json::from_str(r#"{"number":"x","map":{}}"#).unwrap();
        assert_eq!(sample.number, 0);
    }

    #[test]
    fn map_loses_only_the_bad_entry() {
        let sample: Sample = serde_json::from_str(r#"{"number":1,"map":{"a":1,"b":"x"}}"#).unwrap();
        assert_eq!(sample.map.len(), 1);
        assert_eq!(sample.map["a"], 1);
    }
}
