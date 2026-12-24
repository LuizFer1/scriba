//! As escolhas da exportação para PDF (Decisão 6).

use scriba_features::export::{ExportOptions, PageSetup, Paper};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

pub const MARGIN_MM_RANGE: std::ops::RangeInclusive<u32> = 5..=50;
const DEFAULT_MARGIN_MM: u32 = 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaperChoice {
    #[default]
    A4,
    Letter,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExportSettings {
    #[serde(deserialize_with = "super::lenient")]
    pub paper: PaperChoice,
    #[serde(deserialize_with = "lenient_margin")]
    pub margin_mm: u32,
    #[serde(deserialize_with = "super::lenient_true")]
    pub title: bool,
    #[serde(deserialize_with = "super::lenient_true")]
    pub page_numbers: bool,
    #[serde(deserialize_with = "super::lenient")]
    pub include_frontmatter: bool,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for ExportSettings {
    fn default() -> Self {
        Self {
            paper: PaperChoice::default(),
            margin_mm: DEFAULT_MARGIN_MM,
            title: true,
            page_numbers: true,
            include_frontmatter: false,
            unknown: Map::new(),
        }
    }
}

fn lenient_margin<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let value = Value::deserialize(deserializer)?;
    let margin = value
        .as_i64()
        .or_else(|| value.as_f64().map(|number| number.round() as i64));
    Ok(margin.map_or(DEFAULT_MARGIN_MM, |margin| {
        margin.clamp(0, i64::from(u32::MAX)) as u32
    }))
}

impl ExportSettings {
    pub(super) fn sanitize(&mut self) {
        self.margin_mm = self
            .margin_mm
            .clamp(*MARGIN_MM_RANGE.start(), *MARGIN_MM_RANGE.end());
    }

    pub fn page_setup(&self) -> PageSetup {
        PageSetup {
            paper: match self.paper {
                PaperChoice::A4 => Paper::A4,
                PaperChoice::Letter => Paper::Letter,
            },
            margin_mm: self.margin_mm,
            page_numbers: self.page_numbers,
        }
    }

    /// As opções do core para a nota `title`; o tema (`tokens`) vem de quem exporta.
    pub fn options(&self, title: &str) -> ExportOptions {
        ExportOptions {
            title: self.title.then(|| title.to_owned()),
            include_frontmatter: self.include_frontmatter,
            page: self.page_setup(),
            ..ExportOptions::default()
        }
    }
}
