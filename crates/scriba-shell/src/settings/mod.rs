//! Preferências do aplicativo, guardadas na pasta de configuração do usuário.
//!
//! O que é do vault fica em `<vault>/.scriba/` (D21); `.obsidian/` nunca é tocada.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

pub(crate) use scriba_core::lenient::{lenient, lenient_map, lenient_true};

mod agents;
mod audio;
pub mod bars;
mod export;
mod folds;
mod palette;
mod recent;
mod session;

pub use agents::AgentAccess;
pub use audio::{AudioSettings, SPEED_RANGE, SoundDevice, Transcription};
pub use export::{ExportSettings, MARGIN_MM_RANGE, PaperChoice};
pub use folds::{FoldedNotes, MAX_FOLDED_NOTES};
pub use palette::{MAX_RECENT_COMMANDS, PaletteMemory};
pub use recent::{RecentNotes, remember_search};
pub use session::{HistoryEntry, PaneSession, VaultSession, WindowRect};

pub const FILE_NAME: &str = "settings.json";
/// Quantos vaults recentes são lembrados (D8).
pub const MAX_RECENT_VAULTS: usize = 12;
pub const FONT_SIZE_RANGE: std::ops::RangeInclusive<f32> = 10.0..=32.0;
pub const UI_FONT_SIZE_RANGE: std::ops::RangeInclusive<f32> = 10.0..=24.0;
pub const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.5..=2.0;
pub const LINE_HEIGHT_RANGE: std::ops::RangeInclusive<f32> = 1.0..=2.5;
pub const LINE_WIDTH_RANGE: std::ops::RangeInclusive<f32> = 480.0..=1600.0;
pub const INDENT_SIZE_RANGE: std::ops::RangeInclusive<u32> = 1..=8;
const DEFAULT_INDENT_SIZE: u32 = 4;

/// Variável que troca a pasta de configuração (testes e instâncias isoladas).
pub const CONFIG_DIR_VAR: &str = "SCRIBA_CONFIG_DIR";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LanguageChoice {
    #[default]
    #[serde(rename = "system")]
    System,
    #[serde(rename = "pt-BR")]
    PtBr,
    #[serde(rename = "en")]
    En,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub theme: ThemeChoice,
    /// Cor de destaque `#rrggbb`; sem valor usa a do tema.
    pub accent: Option<String>,
    pub language: LanguageChoice,
    /// Escala da interface, de 0,5 a 2,0 em passos de 0,1.
    #[serde(deserialize_with = "lenient_f32_one")]
    pub zoom: f32,
    /// Sem valor usa a fonte do sistema.
    #[serde(deserialize_with = "lenient")]
    pub ui_font: Option<String>,
    #[serde(deserialize_with = "lenient_ui_font_size")]
    pub ui_font_size: f32,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::default(),
            accent: None,
            language: LanguageChoice::default(),
            zoom: 1.0,
            ui_font: None,
            ui_font_size: crate::theme::UI_FONT_SIZE,
            unknown: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EditorAppearance {
    /// Sem valor usa a fonte do sistema.
    pub text_font: Option<String>,
    pub code_font: Option<String>,
    pub font_size: f32,
    /// Múltiplo do tamanho da fonte.
    pub line_height: f32,
    pub max_line_width: f32,
    /// Decisão 7: prévia de links ao passar o mouse; ligada por padrão.
    #[serde(deserialize_with = "lenient_true")]
    pub hover_preview: bool,
    /// Decisão 8: só guardado aqui; o editor ainda não numera as linhas.
    #[serde(deserialize_with = "lenient")]
    pub line_numbers: bool,
    #[serde(deserialize_with = "lenient_true")]
    pub auto_pair: bool,
    /// Mostra o título da nota dentro dela, acima das Properties.
    #[serde(deserialize_with = "lenient_true")]
    pub inline_title: bool,
    #[serde(deserialize_with = "lenient")]
    pub indent_with: IndentWith,
    #[serde(deserialize_with = "lenient_indent_size")]
    pub indent_size: u32,
    /// Modo em que as abas novas abrem.
    #[serde(deserialize_with = "lenient")]
    pub default_mode: DefaultMode,
    #[serde(deserialize_with = "lenient")]
    pub properties: PropertiesView,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IndentWith {
    #[default]
    Tab,
    Spaces,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DefaultMode {
    #[default]
    Live,
    Source,
    Reading,
}

/// Como o bloco de Properties aparece na nota.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PropertiesView {
    #[default]
    Visible,
    Hidden,
    Source,
}

impl Default for EditorAppearance {
    fn default() -> Self {
        Self {
            text_font: None,
            code_font: None,
            font_size: 17.0,
            line_height: 1.65,
            max_line_width: 760.0,
            hover_preview: true,
            line_numbers: false,
            auto_pair: true,
            inline_title: true,
            indent_with: IndentWith::default(),
            indent_size: DEFAULT_INDENT_SIZE,
            default_mode: DefaultMode::default(),
            properties: PropertiesView::default(),
            unknown: Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(deserialize_with = "lenient")]
    pub appearance: Appearance,
    #[serde(deserialize_with = "lenient")]
    pub editor: EditorAppearance,
    #[serde(deserialize_with = "lenient")]
    pub export: ExportSettings,
    #[serde(
        deserialize_with = "lenient",
        skip_serializing_if = "AudioSettings::is_default"
    )]
    pub audio: AudioSettings,
    /// D14: ligado por padrão.
    #[serde(deserialize_with = "lenient_true")]
    pub autosave: bool,
    /// D26: verificar e baixar atualizações; ligado por padrão.
    #[serde(deserialize_with = "lenient_true")]
    pub auto_update: bool,
    #[serde(deserialize_with = "lenient")]
    pub recent_vaults: Vec<PathBuf>,
    /// Quando cada vault recente foi aberto (segundos desde 1970, UTC), pelo caminho.
    #[serde(deserialize_with = "lenient_map")]
    pub vaults_opened: BTreeMap<String, i64>,
    /// Pastas com `.obsidian/` que o usuário pediu para abrir só como nota.
    #[serde(deserialize_with = "lenient")]
    pub standalone_folders: Vec<PathBuf>,
    #[serde(deserialize_with = "lenient")]
    pub last_vault: Option<PathBuf>,
    #[serde(deserialize_with = "lenient")]
    pub sessions: BTreeMap<String, VaultSession>,
    #[serde(deserialize_with = "lenient")]
    pub window: Option<WindowRect>,
    /// Comando -> atalho; texto vazio remove o atalho (D22).
    #[serde(deserialize_with = "lenient")]
    pub keybindings: BTreeMap<String, String>,
    /// Comando -> quem ficou com o atalho dele enquanto o plugin estava desligado.
    #[serde(
        deserialize_with = "lenient_map",
        skip_serializing_if = "BTreeMap::is_empty"
    )]
    pub yielded_shortcuts: BTreeMap<String, String>,
    /// Só o que o usuário escolheu: plugin e se está ligado. Ausente é ligado.
    #[serde(deserialize_with = "lenient_map")]
    pub plugins: BTreeMap<String, bool>,
    /// Instalação nova, que ainda não disse com quais plugins começar.
    #[serde(
        deserialize_with = "lenient",
        skip_serializing_if = "std::ops::Not::not"
    )]
    pub choose_plugins: bool,
    /// D5/D30: só guardado por enquanto.
    #[serde(deserialize_with = "lenient")]
    pub run_in_background: bool,
    #[serde(deserialize_with = "lenient")]
    pub start_with_system: bool,
    /// Comandos fixados e recentes da paleta (global).
    #[serde(deserialize_with = "lenient")]
    pub palette: PaletteMemory,
    /// Ids das vistas no trilho, em ordem; sem a chave, todas.
    #[serde(deserialize_with = "lenient")]
    pub ribbon: Option<Vec<String>>,
    /// Itens da barra de estado, em ordem; sem a chave, todos.
    #[serde(deserialize_with = "lenient")]
    pub status_bar: Option<Vec<String>>,
    /// Acesso do servidor MCP por vault (chave: `vault_key`); sem entrada, desligado.
    #[serde(deserialize_with = "lenient_map")]
    pub agent_access: BTreeMap<String, AgentAccess>,
    /// Chaves que esta versão não conhece são preservadas.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: Appearance::default(),
            editor: EditorAppearance::default(),
            export: ExportSettings::default(),
            audio: AudioSettings::default(),
            autosave: true,
            auto_update: true,
            recent_vaults: Vec::new(),
            vaults_opened: BTreeMap::new(),
            standalone_folders: Vec::new(),
            last_vault: None,
            sessions: BTreeMap::new(),
            window: None,
            keybindings: BTreeMap::new(),
            yielded_shortcuts: BTreeMap::new(),
            plugins: BTreeMap::new(),
            choose_plugins: false,
            run_in_background: false,
            start_with_system: false,
            palette: PaletteMemory::default(),
            ribbon: None,
            status_bar: None,
            agent_access: BTreeMap::new(),
            unknown: Map::new(),
        }
    }
}

fn lenient_indent_size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u32, D::Error> {
    let value = Value::deserialize(deserializer)?;
    let size = value
        .as_i64()
        .or_else(|| value.as_f64().map(|number| number.round() as i64));
    Ok(size.map_or(DEFAULT_INDENT_SIZE, |size| {
        size.clamp(0, i64::from(u32::MAX)) as u32
    }))
}

fn lenient_f32<'de, D: Deserializer<'de>>(deserializer: D, fallback: f32) -> Result<f32, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(value.as_f64().map_or(fallback, |number| number as f32))
}

fn lenient_f32_one<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    lenient_f32(deserializer, 1.0)
}

fn lenient_ui_font_size<'de, D: Deserializer<'de>>(deserializer: D) -> Result<f32, D::Error> {
    lenient_f32(deserializer, crate::theme::UI_FONT_SIZE)
}

impl Settings {
    /// Lê as preferências de `dir`. Só sem o arquivo os plugins ficam por
    /// escolher. Um arquivo ilegível é copiado para `settings.json.bak` antes de
    /// se voltar aos padrões.
    pub fn load(dir: &Path) -> Settings {
        let path = dir.join(FILE_NAME);
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) => {
                return Settings {
                    choose_plugins: error.kind() == ErrorKind::NotFound,
                    ..Settings::default()
                };
            }
        };
        Self::parse(&bytes).unwrap_or_else(|error| {
            let backup = dir.join(format!("{FILE_NAME}.bak"));
            eprintln!(
                "scriba: {} ilegível ({error}); cópia em {}",
                path.display(),
                backup.display()
            );
            if let Err(error) = std::fs::write(&backup, &bytes) {
                eprintln!("scriba: não foi possível guardar a cópia: {error}");
            }
            Settings::default()
        })
    }

    /// Se o usuário quer o plugin ligado; sem escolha, sim.
    pub fn chosen(&self, id: &str) -> bool {
        self.plugins.get(id).copied().unwrap_or(true)
    }

    /// Como `load`, sem efeito colateral: serve ao servidor MCP, que relê a cada chamada.
    pub fn read(dir: &Path) -> Settings {
        let bytes = std::fs::read(dir.join(FILE_NAME)).unwrap_or_default();
        Self::parse(&bytes).unwrap_or_default()
    }

    fn parse(bytes: &[u8]) -> Result<Settings, serde_json::Error> {
        let mut settings: Settings = serde_json::from_slice(bytes)?;
        settings.sanitize();
        Ok(settings)
    }

    /// Grava de forma atômica (arquivo temporário + renomear).
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_vec_pretty(self)?;
        scriba_core::atomic::write_atomic(&dir.join(FILE_NAME), &json)
    }

    /// Traz números fora de faixa para valores utilizáveis.
    pub fn sanitize(&mut self) {
        self.export.sanitize();
        self.audio.sanitize();
        let defaults = EditorAppearance::default();
        let editor = &mut self.editor;
        let appearance = &mut self.appearance;
        let zoom = if appearance.zoom.is_finite() {
            appearance.zoom
        } else {
            1.0
        };
        editor.indent_size = editor
            .indent_size
            .clamp(*INDENT_SIZE_RANGE.start(), *INDENT_SIZE_RANGE.end());
        appearance.zoom =
            (zoom.clamp(*ZOOM_RANGE.start(), *ZOOM_RANGE.end()) * 10.0).round() / 10.0;
        for (value, range, fallback) in [
            (
                &mut appearance.ui_font_size,
                UI_FONT_SIZE_RANGE,
                crate::theme::UI_FONT_SIZE,
            ),
            (&mut editor.font_size, FONT_SIZE_RANGE, defaults.font_size),
            (
                &mut editor.line_height,
                LINE_HEIGHT_RANGE,
                defaults.line_height,
            ),
            (
                &mut editor.max_line_width,
                LINE_WIDTH_RANGE,
                defaults.max_line_width,
            ),
        ] {
            *value = if value.is_finite() {
                value.clamp(*range.start(), *range.end())
            } else {
                fallback
            };
        }
    }

    /// Coloca `vault`, aberto em `at`, no topo dos recentes e o marca como o
    /// último aberto.
    pub fn remember_vault(&mut self, vault: &Path, at: i64) {
        self.recent_vaults.retain(|path| path != vault);
        self.recent_vaults.insert(0, vault.to_owned());
        self.recent_vaults.truncate(MAX_RECENT_VAULTS);
        self.vaults_opened.insert(vault.display().to_string(), at);
        self.keep_opened_of_recent();
        self.last_vault = Some(vault.to_owned());
    }

    /// Quando `vault` foi aberto pela última vez, se ainda é recente.
    pub fn vault_opened(&self, vault: &Path) -> Option<i64> {
        self.vaults_opened
            .get(&vault.display().to_string())
            .copied()
    }

    fn keep_opened_of_recent(&mut self) {
        let recent: Vec<String> = self
            .recent_vaults
            .iter()
            .map(|path| path.display().to_string())
            .collect();
        self.vaults_opened.retain(|path, _| recent.contains(path));
    }

    pub fn forget_vault(&mut self, vault: &Path) {
        self.recent_vaults.retain(|path| path != vault);
        self.keep_opened_of_recent();
        if self.last_vault.as_deref() == Some(vault) {
            self.last_vault = None;
        }
    }
}

/// Pasta de configuração do usuário para o sistema e ambiente dados.
pub fn config_dir_from(windows: bool, var: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let set = |name: &str| {
        var(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    if let Some(dir) = set(CONFIG_DIR_VAR) {
        return Some(dir);
    }
    if windows {
        return set("APPDATA").map(|dir| dir.join("Scriba"));
    }
    set("XDG_CONFIG_HOME")
        .or_else(|| set("HOME").map(|home| home.join(".config")))
        .map(|dir| dir.join("scriba"))
}

/// Pasta do que pode ser refeito (cache do índice, downloads): fora do vault e
/// do que é sincronizado. Com [`CONFIG_DIR_VAR`], a própria pasta de
/// configuração.
pub fn local_dir() -> PathBuf {
    let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
    if var(CONFIG_DIR_VAR).is_none() {
        let cache = if cfg!(windows) {
            var("LOCALAPPDATA").map(PathBuf::from)
        } else {
            var("XDG_CACHE_HOME")
                .map(PathBuf::from)
                .or_else(|| var("HOME").map(|home| PathBuf::from(home).join(".cache")))
        };
        if let Some(cache) = cache {
            let name = if cfg!(windows) { "Scriba" } else { "scriba" };
            return cache.join(name);
        }
    }
    config_dir()
}

/// Pasta de configuração deste processo.
pub fn config_dir() -> PathBuf {
    config_dir_from(cfg!(windows), |name| std::env::var_os(name))
        .unwrap_or_else(|| PathBuf::from(".scriba-config"))
}
#[cfg(test)]
mod tests;
