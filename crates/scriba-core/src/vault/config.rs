//! `<vault>/.scriba/config.json`: as configurações que dependem do vault.

use std::path::Path;

use serde::de::Deserializer;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::{AttachmentLocation, TreeSort, path_inside};
use crate::lenient::lenient;
use crate::links::{LinkFormat, LinkStyle};

pub const SCRIBA_DIR: &str = ".scriba";
pub const CONFIG_FILE: &str = "config.json";

/// Pasta das notas de evento criadas pelos alarmes. Fica entre as chaves livres
/// de [`VaultConfig`], de onde as vistas a leem.
const EVENTS_FOLDER: &str = "events_folder";
const DEFAULT_EVENTS_FOLDER: &str = "Eventos";

/// Configurações que dependem do vault.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultConfig {
    /// Pasta das notas diárias; vazio é a raiz.
    #[serde(deserialize_with = "lenient")]
    pub daily_folder: String,
    /// Nome do arquivo (`YYYY`, `MM`, `DD`...); `/` cria subpastas.
    #[serde(deserialize_with = "lenient_daily_format")]
    pub daily_format: String,
    /// Modelo da nota diária, relativo ao vault; vazio é uma nota em branco.
    #[serde(deserialize_with = "lenient")]
    pub daily_template: String,
    #[serde(deserialize_with = "lenient_templates_folder")]
    pub templates_folder: String,
    /// Formato da data inserida pelos comandos (`YYYY`, `MM`, `DD`).
    #[serde(deserialize_with = "lenient_date_format")]
    pub date_format: String,
    /// Formato da hora inserida pelos comandos (`HH`, `mm`, `ss`).
    #[serde(deserialize_with = "lenient_time_format")]
    pub time_format: String,
    #[serde(deserialize_with = "lenient")]
    pub link_format: LinkFormat,
    #[serde(deserialize_with = "lenient")]
    pub link_style: LinkStyle,
    #[serde(deserialize_with = "lenient")]
    pub attachment_location: AttachmentLocation,
    /// Pasta dos anexos; só vale em `folder` e `note_subfolder`.
    #[serde(deserialize_with = "lenient")]
    pub attachment_folder: String,
    /// Pastas fora da busca, do quick switcher, do grafo e das tarefas; seguem na
    /// árvore e os links para elas funcionam (D3).
    #[serde(deserialize_with = "lenient")]
    pub excluded_folders: Vec<String>,
    #[serde(deserialize_with = "lenient")]
    pub tree_sort: TreeSort,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

/// Como `lenient`, mas um tipo errado volta ao padrão da chave, não a vazio.
fn lenient_text<'de, D: Deserializer<'de>>(
    deserializer: D,
    default: &str,
) -> Result<String, D::Error> {
    Ok(Value::deserialize(deserializer)?
        .as_str()
        .unwrap_or(default)
        .to_owned())
}

macro_rules! lenient_text_default {
    ($name:ident, $default:expr) => {
        fn $name<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
            lenient_text(deserializer, $default)
        }
    };
}
lenient_text_default!(lenient_daily_format, "YYYY-MM-DD");
lenient_text_default!(lenient_templates_folder, "Templates");
lenient_text_default!(lenient_date_format, "YYYY-MM-DD");
lenient_text_default!(lenient_time_format, "HH:mm");

impl VaultConfig {
    /// Vazio é a raiz.
    pub fn events_folder(&self) -> &str {
        self.unknown
            .get(EVENTS_FOLDER)
            .and_then(Value::as_str)
            .unwrap_or(DEFAULT_EVENTS_FOLDER)
    }

    pub fn set_events_folder(&mut self, folder: String) {
        self.unknown
            .insert(EVENTS_FOLDER.to_owned(), Value::String(folder));
    }

    /// Lê `<root>/.scriba/config.json`; qualquer erro dá o padrão. Nunca grava,
    /// nem um `.bak`: é a leitura de quem não escreve em `.scriba/` (C6, C7).
    pub fn read(root: &Path) -> Self {
        path_inside(root, Path::new(SCRIBA_DIR).join(CONFIG_FILE))
            .and_then(std::fs::read)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }
}

impl Default for VaultConfig {
    fn default() -> Self {
        Self {
            daily_folder: String::new(),
            daily_format: "YYYY-MM-DD".into(),
            daily_template: String::new(),
            templates_folder: "Templates".into(),
            date_format: "YYYY-MM-DD".into(),
            time_format: "HH:mm".into(),
            link_format: LinkFormat::default(),
            link_style: LinkStyle::default(),
            attachment_location: AttachmentLocation::default(),
            attachment_folder: String::new(),
            excluded_folders: Vec::new(),
            tree_sort: TreeSort::default(),
            unknown: Map::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load_config(json: &str) -> (tempfile::TempDir, VaultConfig) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(SCRIBA_DIR)).unwrap();
        std::fs::write(dir.path().join(SCRIBA_DIR).join(CONFIG_FILE), json).unwrap();
        let config = VaultConfig::read(dir.path());
        (dir, config)
    }

    #[test]
    fn read_never_writes() {
        let dir = tempfile::tempdir().unwrap();
        let scriba = dir.path().join(SCRIBA_DIR);
        std::fs::create_dir(&scriba).unwrap();
        std::fs::write(scriba.join(CONFIG_FILE), "{ não é json").unwrap();
        assert_eq!(VaultConfig::read(dir.path()), VaultConfig::default());
        let names: Vec<_> = std::fs::read_dir(&scriba).unwrap().flatten().collect();
        assert_eq!(names.len(), 1);
        assert_eq!(
            VaultConfig::read(&dir.path().join("ausente")),
            VaultConfig::default()
        );
    }

    #[test]
    fn a_wrong_type_resets_only_that_key() {
        let (dir, config) =
            load_config(r#"{"date_format": 5, "daily_folder": "Diario", "time_format": "HH"}"#);
        assert_eq!(config.date_format, "YYYY-MM-DD");
        assert_eq!(config.daily_folder, "Diario");
        assert_eq!(config.time_format, "HH");
        assert!(!dir.path().join(SCRIBA_DIR).join("config.json.bak").exists());
    }

    #[test]
    fn unknown_vault_keys_survive_a_save() {
        let (dir, config) = load_config(r#"{"future": {"a": 1}, "events_folder": "Ev"}"#);
        let path = dir.path().join(SCRIBA_DIR).join(CONFIG_FILE);
        std::fs::write(&path, serde_json::to_vec_pretty(&config).unwrap()).unwrap();
        let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["future"]["a"], 1);
        assert_eq!(saved["events_folder"], "Ev");
        assert_eq!(saved["link_format"], "shortest");
        assert_eq!(saved["tree_sort"], "name");
    }

    #[test]
    fn the_files_and_links_keys_have_obsidian_defaults() {
        let (_dir, config) = load_config("{}");
        assert_eq!(config.link_format, LinkFormat::Shortest);
        assert_eq!(config.link_style, LinkStyle::Wiki);
        assert_eq!(config.attachment_location, AttachmentLocation::VaultRoot);
        assert!(config.attachment_folder.is_empty());
        assert!(config.excluded_folders.is_empty());
        assert_eq!(config.tree_sort, TreeSort::Name);
    }

    #[test]
    fn a_misspelled_enum_value_falls_back_to_its_default() {
        let (dir, config) = load_config(
            r#"{"link_format": "curto", "link_style": "markdown", "excluded_folders": ["A"], "daily_folder": "D"}"#,
        );
        assert_eq!(config.link_format, LinkFormat::Shortest);
        assert_eq!(config.link_style, LinkStyle::Markdown);
        assert_eq!(config.excluded_folders, ["A"]);
        assert_eq!(config.daily_folder, "D");
        assert!(!dir.path().join(SCRIBA_DIR).join("config.json.bak").exists());
    }
}
