//! Um elemento do desenho: o JSON que veio e os campos comuns já lidos.

use serde::de::value::MapDeserializer;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::MAX_POINTS;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    Rectangle,
    Diamond,
    Ellipse,
    Line,
    Arrow,
    Freedraw,
    Text,
    Image,
    Frame,
    /// O que o Scriba não conhece: fica no arquivo como veio.
    #[default]
    Unknown,
}

impl Kind {
    fn of(raw: &Map<String, Value>) -> Self {
        match raw.get("type").and_then(Value::as_str) {
            Some("rectangle") => Self::Rectangle,
            Some("diamond") => Self::Diamond,
            Some("ellipse") => Self::Ellipse,
            Some("line") => Self::Line,
            Some("arrow") => Self::Arrow,
            Some("freedraw") => Self::Freedraw,
            Some("text") => Self::Text,
            Some("image") => Self::Image,
            Some("frame") => Self::Frame,
            _ => Self::Unknown,
        }
    }
}

/// Os valores dos campos são os do arquivo. Um campo ausente, `null` ou de outro
/// tipo tem aqui o padrão do Excalidraw, que só é gravado se o valor mudar.
///
/// Só o que é próprio de um tipo (`points`, `text`, `fileId`…) fica em `raw`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Element {
    #[serde(skip)]
    pub raw: Map<String, Value>,
    #[serde(skip)]
    pub kind: Kind,
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub angle: f64,
    pub stroke_color: String,
    pub background_color: String,
    pub fill_style: String,
    pub stroke_width: f64,
    pub stroke_style: String,
    pub roughness: f64,
    pub roundness: Option<Value>,
    pub opacity: f64,
    pub seed: i64,
    pub group_ids: Vec<String>,
    pub bound_elements: Vec<Value>,
    pub link: Option<String>,
    pub locked: bool,
    pub is_deleted: bool,
}

impl Default for Element {
    fn default() -> Self {
        Self {
            raw: Map::new(),
            kind: Kind::Unknown,
            id: String::new(),
            x: 0.,
            y: 0.,
            width: 0.,
            height: 0.,
            angle: 0.,
            stroke_color: "#1e1e1e".into(),
            background_color: "transparent".into(),
            fill_style: "solid".into(),
            stroke_width: 2.,
            stroke_style: "solid".into(),
            roughness: 1.,
            roundness: None,
            opacity: 100.,
            seed: 1,
            group_ids: Vec::new(),
            bound_elements: Vec::new(),
            link: None,
            locked: false,
            is_deleted: false,
        }
    }
}

impl Element {
    pub fn new(raw: Map<String, Value>) -> Self {
        let mut element = Self::fields(&raw);
        element.kind = Kind::of(&raw);
        element.raw = raw;
        element
    }

    /// Os campos comuns de `raw`. Cada um é provado sozinho, para um valor
    /// estranho não derrubar os outros.
    fn fields(raw: &Map<String, Value>) -> Self {
        fn read<'a>(
            entries: impl Iterator<Item = (&'a String, &'a Value)>,
        ) -> serde_json::Result<Element> {
            let entries = entries.map(|(key, value)| (key.as_str(), value));
            Element::deserialize(MapDeserializer::new(entries))
        }
        let valid = raw
            .iter()
            .filter(|&entry| read(std::iter::once(entry)).is_ok());
        read(valid).unwrap_or_default()
    }

    /// O JSON do elemento: o que veio, com os campos comuns que mudaram.
    pub fn merged(&self) -> Map<String, Value> {
        let mut out = self.raw.clone();
        let (before, now) = (Self::fields(&self.raw).to_map(), self.to_map());
        for (key, value) in now {
            if before.get(&key) != Some(&value) {
                out.insert(key, value);
            }
        }
        out
    }

    fn to_map(&self) -> Map<String, Value> {
        match serde_json::to_value(self) {
            Ok(Value::Object(map)) => map,
            _ => Map::new(),
        }
    }

    /// A forma ou seta em que um texto está escrito.
    pub fn container_id(&self) -> Option<&str> {
        self.raw.get("containerId")?.as_str()
    }

    /// O nome da imagem em `files` ou na lista da nota.
    pub fn file_id(&self) -> Option<&str> {
        self.raw.get("fileId")?.as_str()
    }

    /// Mais pontos do que se abre.
    pub(super) fn has_too_many_points(&self) -> bool {
        let points = self.raw.get("points").and_then(Value::as_array);
        points.is_some_and(|points| points.len() > MAX_POINTS)
    }

    /// O texto como foi escrito, com os `[[links]]`, se o elemento é de texto.
    pub fn source_text(&self) -> Option<&str> {
        if self.kind != Kind::Text {
            return None;
        }
        ["rawText", "originalText", "text"]
            .iter()
            .find_map(|key| self.raw.get(*key)?.as_str())
    }

    pub fn set_source_text(&mut self, text: &str) {
        for key in ["text", "originalText", "rawText"] {
            // `rawText` é do plugin do Obsidian: só quem já tem continua com ele.
            if key != "rawText" || self.raw.contains_key(key) {
                self.raw.insert(key.into(), text.into());
            }
        }
    }
}
