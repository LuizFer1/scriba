//! Preferências do aplicativo, guardadas na pasta de configuração do usuário.
//!
//! O que é do vault fica em `<vault>/.scriba/` (D21); `.obsidian/` nunca é tocada.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};

pub const FILE_NAME: &str = "settings.json";
/// Quantos vaults recentes são lembrados (D8).
pub const MAX_RECENT_VAULTS: usize = 12;
pub const FONT_SIZE_RANGE: std::ops::RangeInclusive<f32> = 10.0..=32.0;
pub const UI_FONT_SIZE_RANGE: std::ops::RangeInclusive<f32> = 10.0..=24.0;
pub const ZOOM_RANGE: std::ops::RangeInclusive<f32> = 0.5..=2.0;
pub const LINE_HEIGHT_RANGE: std::ops::RangeInclusive<f32> = 1.0..=2.5;
pub const LINE_WIDTH_RANGE: std::ops::RangeInclusive<f32> = 480.0..=1600.0;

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
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for EditorAppearance {
    fn default() -> Self {
        Self {
            text_font: None,
            code_font: None,
            font_size: 15.0,
            line_height: 1.6,
            max_line_width: 760.0,
            hover_preview: true,
            unknown: Map::new(),
        }
    }
}

/// Um painel de abas salvo; os caminhos são relativos ao vault, com `/`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PaneSession {
    pub tabs: Vec<String>,
    pub active: usize,
    /// Pilha de notas visitadas, da mais antiga à mais nova.
    pub history: Vec<HistoryEntry>,
    /// Entrada atual de `history`.
    pub history_at: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HistoryEntry {
    pub path: String,
    pub cursor: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultSession {
    pub panes: Vec<PaneSession>,
    pub active_pane: usize,
    /// Pastas abertas na árvore.
    pub expanded: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    #[serde(deserialize_with = "lenient")]
    pub appearance: Appearance,
    #[serde(deserialize_with = "lenient")]
    pub editor: EditorAppearance,
    /// D14: ligado por padrão.
    #[serde(deserialize_with = "lenient_true")]
    pub autosave: bool,
    /// D26: verificar e baixar atualizações; ligado por padrão.
    #[serde(deserialize_with = "lenient_true")]
    pub auto_update: bool,
    #[serde(deserialize_with = "lenient")]
    pub recent_vaults: Vec<PathBuf>,
    #[serde(deserialize_with = "lenient")]
    pub last_vault: Option<PathBuf>,
    #[serde(deserialize_with = "lenient")]
    pub sessions: BTreeMap<String, VaultSession>,
    #[serde(deserialize_with = "lenient")]
    pub window: Option<WindowRect>,
    /// Comando -> atalho; texto vazio remove o atalho (D22).
    #[serde(deserialize_with = "lenient")]
    pub keybindings: BTreeMap<String, String>,
    /// D5/D30: só guardado por enquanto.
    #[serde(deserialize_with = "lenient")]
    pub run_in_background: bool,
    #[serde(deserialize_with = "lenient")]
    pub start_with_system: bool,
    /// Chaves que esta versão não conhece são preservadas.
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            appearance: Appearance::default(),
            editor: EditorAppearance::default(),
            autosave: true,
            auto_update: true,
            recent_vaults: Vec::new(),
            last_vault: None,
            sessions: BTreeMap::new(),
            window: None,
            keybindings: BTreeMap::new(),
            run_in_background: false,
            start_with_system: false,
            unknown: Map::new(),
        }
    }
}

/// Um valor do tipo errado volta ao padrão sem descartar o resto do arquivo.
pub(crate) fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned + Default>(
    deserializer: D,
) -> Result<T, D::Error> {
    let value = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).unwrap_or_default())
}

fn lenient_true<'de, D: Deserializer<'de>>(deserializer: D) -> Result<bool, D::Error> {
    Ok(Value::deserialize(deserializer)?.as_bool().unwrap_or(true))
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
    /// Lê as preferências de `dir`. Um arquivo ilegível é copiado para
    /// `settings.json.bak` antes de se voltar aos padrões.
    pub fn load(dir: &Path) -> Settings {
        let path = dir.join(FILE_NAME);
        let Ok(bytes) = std::fs::read(&path) else {
            return Settings::default();
        };
        match serde_json::from_slice::<Settings>(&bytes) {
            Ok(mut settings) => {
                settings.sanitize();
                settings
            }
            Err(error) => {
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
            }
        }
    }

    /// Grava de forma atômica (arquivo temporário + renomear).
    pub fn save(&self, dir: &Path) -> std::io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let json = serde_json::to_vec_pretty(self)?;
        let temporary = dir.join(format!("{FILE_NAME}.{}.tmp", std::process::id()));
        let written = std::fs::File::create(&temporary).and_then(|mut file| {
            file.write_all(&json)?;
            file.sync_all()
        });
        let result = written.and_then(|()| std::fs::rename(&temporary, dir.join(FILE_NAME)));
        if result.is_err() {
            let _ = std::fs::remove_file(&temporary);
        }
        result
    }

    /// Traz números fora de faixa para valores utilizáveis.
    pub fn sanitize(&mut self) {
        let defaults = EditorAppearance::default();
        let editor = &mut self.editor;
        let appearance = &mut self.appearance;
        let zoom = if appearance.zoom.is_finite() {
            appearance.zoom
        } else {
            1.0
        };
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

    /// Coloca `vault` no topo dos recentes e o marca como o último aberto.
    pub fn remember_vault(&mut self, vault: &Path) {
        self.recent_vaults.retain(|path| path != vault);
        self.recent_vaults.insert(0, vault.to_owned());
        self.recent_vaults.truncate(MAX_RECENT_VAULTS);
        self.last_vault = Some(vault.to_owned());
    }

    pub fn forget_vault(&mut self, vault: &Path) {
        self.recent_vaults.retain(|path| path != vault);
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
mod tests {
    use super::*;

    fn sample() -> Settings {
        let mut settings = Settings::default();
        settings.appearance.theme = ThemeChoice::Dark;
        settings.appearance.accent = Some("#00bc7d".into());
        settings.appearance.language = LanguageChoice::PtBr;
        settings.editor.text_font = Some("Georgia".into());
        settings.editor.font_size = 17.0;
        settings.autosave = false;
        settings.recent_vaults = vec![PathBuf::from("/notas/ção")];
        settings.last_vault = Some(PathBuf::from("/notas/ção"));
        settings.sessions.insert(
            "/notas/ção".into(),
            VaultSession {
                panes: vec![PaneSession {
                    tabs: vec!["a.md".into(), "pasta/á.md".into()],
                    active: 1,
                    history: vec![
                        HistoryEntry {
                            path: "a.md".into(),
                            cursor: 4,
                        },
                        HistoryEntry {
                            path: "pasta/á.md".into(),
                            cursor: 0,
                        },
                    ],
                    history_at: 1,
                }],
                active_pane: 0,
                expanded: vec!["pasta".into()],
            },
        );
        settings.window = Some(WindowRect {
            x: 10.0,
            y: 20.0,
            width: 1000.0,
            height: 700.0,
            maximized: true,
        });
        settings
            .keybindings
            .insert("note.new".into(), "ctrl-alt-n".into());
        settings.run_in_background = true;
        settings.start_with_system = true;
        settings
    }

    #[test]
    fn saved_settings_load_back_equal() {
        let dir = tempfile::tempdir().unwrap();
        let settings = sample();
        settings.save(dir.path()).unwrap();
        assert_eq!(Settings::load(dir.path()), settings);
        // Nenhum temporário sobra.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_session_without_history_still_loads() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE_NAME),
            r#"{"sessions":{"/v":{"panes":[{"tabs":["a.md"],"active":0}]}}}"#,
        )
        .unwrap();
        let pane = &Settings::load(dir.path()).sessions["/v"].panes[0];
        assert_eq!(pane.tabs, ["a.md"]);
        assert!(pane.history.is_empty());
        assert_eq!(pane.history_at, 0);
    }

    #[test]
    fn a_missing_file_means_defaults_with_autosave_on() {
        let dir = tempfile::tempdir().unwrap();
        let settings = Settings::load(dir.path());
        assert_eq!(settings, Settings::default());
        assert!(settings.autosave);
        assert!(!settings.start_with_system);
    }

    #[test]
    fn unknown_keys_survive_a_load_and_save() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE_NAME),
            r#"{"future":{"x":1},"appearance":{"theme":"light","glow":2},"editor":{"ruler":80}}"#,
        )
        .unwrap();
        let settings = Settings::load(dir.path());
        assert_eq!(settings.appearance.theme, ThemeChoice::Light);
        assert_eq!(
            settings.editor.font_size,
            EditorAppearance::default().font_size
        );
        settings.save(dir.path()).unwrap();
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap())
                .unwrap();
        assert_eq!(saved["future"]["x"], 1);
        assert_eq!(saved["appearance"]["glow"], 2);
        assert_eq!(saved["editor"]["ruler"], 80);
    }

    #[test]
    fn hover_preview_defaults_to_true_when_absent() {
        assert!(EditorAppearance::default().hover_preview);
        let editor: EditorAppearance = serde_json::from_str("{}").unwrap();
        assert!(editor.hover_preview);
    }

    #[test]
    fn a_wrongly_typed_hover_preview_keeps_the_rest_of_the_editor() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE_NAME),
            r#"{"editor":{"hover_preview":"x","font_size":18,"ruler":80}}"#,
        )
        .unwrap();
        let settings = Settings::load(dir.path());
        assert!(settings.editor.hover_preview);
        assert_eq!(settings.editor.font_size, 18.0);
        settings.save(dir.path()).unwrap();
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.path().join(FILE_NAME)).unwrap())
                .unwrap();
        assert_eq!(saved["editor"]["ruler"], 80);
        assert_eq!(saved["editor"]["hover_preview"], true);
    }

    #[test]
    fn a_corrupt_file_is_backed_up_and_replaced_by_defaults() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE_NAME), "{ \"autosave\": fal").unwrap();
        assert_eq!(Settings::load(dir.path()), Settings::default());
        let backup = std::fs::read_to_string(dir.path().join("settings.json.bak")).unwrap();
        assert_eq!(backup, "{ \"autosave\": fal");
    }

    #[test]
    fn a_wrongly_typed_value_only_resets_its_own_section() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE_NAME),
            r#"{"editor":"big","autosave":"yes","appearance":{"theme":"dark"}}"#,
        )
        .unwrap();
        let settings = Settings::load(dir.path());
        assert_eq!(settings.editor, EditorAppearance::default());
        assert!(settings.autosave);
        assert_eq!(settings.appearance.theme, ThemeChoice::Dark);
        assert!(!dir.path().join("settings.json.bak").exists());
    }

    #[test]
    fn out_of_range_numbers_are_clamped() {
        let mut settings = Settings::default();
        settings.editor.font_size = 400.0;
        settings.editor.line_height = 0.0;
        settings.editor.max_line_width = f32::NAN;
        settings.sanitize();
        assert_eq!(settings.editor.font_size, *FONT_SIZE_RANGE.end());
        assert_eq!(settings.editor.line_height, *LINE_HEIGHT_RANGE.start());
        assert_eq!(
            settings.editor.max_line_width,
            EditorAppearance::default().max_line_width
        );
    }

    #[test]
    fn recent_vaults_keep_the_newest_first_without_repeats() {
        let mut settings = Settings::default();
        for index in 0..MAX_RECENT_VAULTS + 3 {
            settings.remember_vault(Path::new(&format!("/v{index}")));
        }
        settings.remember_vault(Path::new("/v5"));
        assert_eq!(settings.recent_vaults.len(), MAX_RECENT_VAULTS);
        assert_eq!(settings.recent_vaults[0], PathBuf::from("/v5"));
        assert_eq!(settings.last_vault, Some(PathBuf::from("/v5")));
        settings.forget_vault(Path::new("/v5"));
        assert!(!settings.recent_vaults.contains(&PathBuf::from("/v5")));
        assert_eq!(settings.last_vault, None);
    }

    #[test]
    fn config_dir_follows_the_platform_convention() {
        let env = |pairs: &'static [(&str, &str)]| {
            move |name: &str| {
                pairs
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, value)| OsString::from(value))
            }
        };
        assert_eq!(
            config_dir_from(true, env(&[("APPDATA", "C:/r")])),
            Some(PathBuf::from("C:/r").join("Scriba"))
        );
        assert_eq!(
            config_dir_from(false, env(&[("XDG_CONFIG_HOME", "/x"), ("HOME", "/h")])),
            Some(PathBuf::from("/x").join("scriba"))
        );
        assert_eq!(
            config_dir_from(false, env(&[("XDG_CONFIG_HOME", ""), ("HOME", "/h")])),
            Some(PathBuf::from("/h").join(".config").join("scriba"))
        );
        assert_eq!(
            config_dir_from(true, env(&[(CONFIG_DIR_VAR, "/o"), ("APPDATA", "C:/r")])),
            Some(PathBuf::from("/o"))
        );
        assert_eq!(config_dir_from(true, env(&[])), None);
    }

    #[test]
    fn zoom_is_clamped_and_rounded_to_a_tenth() {
        for (given, expected) in [
            (0.1, 0.5),
            (3.0, 2.0),
            (1.04, 1.0),
            (1.26, 1.3),
            (f32::NAN, 1.0),
        ] {
            let mut settings = Settings::default();
            settings.appearance.zoom = given;
            settings.sanitize();
            assert_eq!(settings.appearance.zoom, expected, "{given}");
        }
    }

    #[test]
    fn an_old_file_without_zoom_loads_at_100_percent() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(FILE_NAME),
            r#"{"appearance":{"theme":"dark","zoom":"big"}}"#,
        )
        .unwrap();
        let appearance = Settings::load(dir.path()).appearance;
        assert_eq!(appearance.theme, ThemeChoice::Dark);
        assert_eq!(appearance.zoom, 1.0);
        assert_eq!(appearance.ui_font_size, crate::theme::UI_FONT_SIZE);
        assert_eq!(appearance.ui_font, None);
    }
}
