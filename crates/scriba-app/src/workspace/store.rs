//! O que é do vault e não é nota: fica em `<vault>/.scriba/` (D21). São as abas
//! abertas, os favoritos e onde estão as notas diárias e os modelos.
//!
//! Um vault aberto só para ver um arquivo (avulso) não ganha a pasta: tudo vale
//! só enquanto o app está aberto.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::{Context, Task};
use scriba_core::frontmatter::PropertyType;
use scriba_core::links::{LinkFormat, LinkStyle};
use scriba_core::vault::{AttachmentLocation, TreeSort, VaultPath};
use serde::de::{DeserializeOwned, Deserializer};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::workspaces::{WorkspacesFile, snapshot};
use crate::settings::{VaultSession, lenient, lenient_map};

pub const DIR: &str = ".scriba";
const CONFIG: &str = "config.json";
const FAVORITES: &str = "favorites.json";
const SESSION: &str = "session.json";
const TYPES: &str = "types.json";
const WORKSPACES: &str = "workspaces.json";

/// Espera antes de gravar, para juntar mudanças seguidas.
const DELAY: Duration = Duration::from_millis(400);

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

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Favorites {
    notes: Vec<String>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

/// `types.json`: o tipo de cada propriedade, para o vault inteiro. Um valor que
/// não é um tipo conhecido perde só aquela chave.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct PropertyTypes {
    #[serde(deserialize_with = "lenient_map")]
    types: BTreeMap<String, PropertyType>,
    #[serde(flatten)]
    unknown: Map<String, Value>,
}

/// Grava por um arquivo temporário e renomeia por cima.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temp = path.with_extension("tmp");
    let mut file = std::fs::File::create(&temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(&temp, path)
}

/// Um arquivo ilegível é guardado ao lado antes de se voltar ao padrão.
fn load<T: DeserializeOwned + Default>(dir: &Path, name: &str) -> T {
    let path = dir.join(name);
    let Ok(bytes) = std::fs::read(&path) else {
        return T::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|error| {
        eprintln!("scriba: {} ilegível: {error}", path.display());
        let _ = std::fs::write(dir.join(format!("{name}.bak")), &bytes);
        T::default()
    })
}

fn save<T: Serialize>(dir: &Path, name: &str, value: &T) {
    let result = serde_json::to_vec_pretty(value)
        .map_err(std::io::Error::from)
        .and_then(|bytes| {
            std::fs::create_dir_all(dir)?;
            write_atomic(&dir.join(name), &bytes)
        });
    if let Err(error) = result {
        eprintln!("scriba: não foi possível gravar {name}: {error}");
    }
}

#[derive(Default)]
pub struct VaultStore {
    /// `<vault>/.scriba`; `None` não grava.
    dir: Option<PathBuf>,
    config: VaultConfig,
    favorites: Vec<VaultPath>,
    session: VaultSession,
    types: PropertyTypes,
    workspaces: WorkspacesFile,
    /// Chaves de `favorites.json` que esta versão não conhece.
    unknown_favorites: Map<String, Value>,
    session_changed: bool,
    pending: Option<Task<()>>,
}

/// A ordem da árvore gravada em `root`, sem abrir o store.
pub(super) fn saved_tree_sort(root: &Path) -> TreeSort {
    load::<VaultConfig>(&root.join(DIR), CONFIG).tree_sort
}

impl VaultStore {
    /// Carrega o que houver em `root`. `persist` falso nunca grava.
    pub fn open(&mut self, root: &Path, persist: bool, cx: &mut Context<Self>) {
        self.close(cx);
        let dir = root.join(DIR);
        self.config = load(&dir, CONFIG);
        let favorites: Favorites = load(&dir, FAVORITES);
        self.favorites = favorites
            .notes
            .iter()
            .filter_map(|path| VaultPath::new(path).ok())
            .collect();
        self.unknown_favorites = favorites.unknown;
        self.session = load(&dir, SESSION);
        self.types = load(&dir, TYPES);
        self.workspaces = load(&dir, WORKSPACES);
        self.dir = persist.then_some(dir);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.flush();
        *self = Self::default();
        cx.notify();
    }

    /// Se a sessão deste vault já foi gravada alguma vez.
    pub fn has_session(&self) -> bool {
        self.dir
            .as_ref()
            .is_some_and(|dir| dir.join(SESSION).is_file())
    }

    pub fn session(&self) -> &VaultSession {
        &self.session
    }

    /// Grava daqui a pouco.
    pub fn set_session(&mut self, session: VaultSession, cx: &mut Context<Self>) {
        if self.session == session {
            return;
        }
        self.session = session;
        self.session_changed = true;
        self.pending = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DELAY).await;
            this.update(cx, |this, _| this.flush()).ok();
        }));
    }

    /// Grava o que está pendente (fechar o vault, sair).
    pub fn flush(&mut self) {
        if std::mem::take(&mut self.session_changed)
            && let Some(dir) = &self.dir
        {
            save(dir, SESSION, &self.session);
        }
    }

    pub fn config(&self) -> &VaultConfig {
        &self.config
    }

    pub fn update_config(&mut self, change: impl FnOnce(&mut VaultConfig), cx: &mut Context<Self>) {
        let before = self.config.clone();
        change(&mut self.config);
        if self.config != before {
            if let Some(dir) = &self.dir {
                save(dir, CONFIG, &self.config);
            }
            cx.notify();
        }
    }

    pub fn types(&self) -> &BTreeMap<String, PropertyType> {
        &self.types.types
    }

    pub fn type_of(&self, key: &str) -> Option<PropertyType> {
        self.types.types.get(key).copied()
    }

    /// `None` tira o tipo registrado da chave.
    pub fn set_type(&mut self, key: &str, kind: Option<PropertyType>, cx: &mut Context<Self>) {
        if self.type_of(key) == kind {
            return;
        }
        match kind {
            Some(kind) => self.types.types.insert(key.to_owned(), kind),
            None => self.types.types.remove(key),
        };
        if let Some(dir) = &self.dir {
            save(dir, TYPES, &self.types);
        }
        cx.notify();
    }

    pub fn workspaces(&self) -> &BTreeMap<String, VaultSession> {
        &self.workspaces.workspaces
    }

    pub fn active_workspace(&self) -> Option<&str> {
        self.workspaces.active.as_deref()
    }

    /// Guarda a sessão sem o histórico, e a marca como a ativa.
    pub fn save_workspace(&mut self, name: &str, session: &VaultSession, cx: &mut Context<Self>) {
        self.workspaces
            .workspaces
            .insert(name.to_owned(), snapshot(session));
        self.workspaces.active = Some(name.to_owned());
        self.save_workspaces(cx);
    }

    pub fn delete_workspace(&mut self, name: &str, cx: &mut Context<Self>) {
        if self.workspaces.workspaces.remove(name).is_none() {
            return;
        }
        if self.workspaces.active.as_deref() == Some(name) {
            self.workspaces.active = None;
        }
        self.save_workspaces(cx);
    }

    pub fn set_active_workspace(&mut self, name: Option<&str>, cx: &mut Context<Self>) {
        if name.is_some_and(|name| !self.workspaces.workspaces.contains_key(name)) {
            return;
        }
        if self.workspaces.active.as_deref() != name {
            self.workspaces.active = name.map(str::to_owned);
            self.save_workspaces(cx);
        }
    }

    fn save_workspaces(&self, cx: &mut Context<Self>) {
        if let Some(dir) = &self.dir {
            save(dir, WORKSPACES, &self.workspaces);
        }
        cx.notify();
    }

    pub fn favorites(&self) -> &[VaultPath] {
        &self.favorites
    }

    pub fn is_favorite(&self, path: &VaultPath) -> bool {
        self.favorites.contains(path)
    }

    fn save_favorites(&self, cx: &mut Context<Self>) {
        if let Some(dir) = &self.dir {
            let favorites = Favorites {
                notes: self.favorites.iter().map(ToString::to_string).collect(),
                unknown: self.unknown_favorites.clone(),
            };
            save(dir, FAVORITES, &favorites);
        }
        cx.notify();
    }

    pub fn toggle_favorite(&mut self, path: &VaultPath, cx: &mut Context<Self>) {
        match self.favorites.iter().position(|favorite| favorite == path) {
            Some(index) => {
                self.favorites.remove(index);
            }
            None => self.favorites.push(path.clone()),
        }
        self.save_favorites(cx);
    }

    /// `old` (nota ou pasta) agora é `new`; `None` foi apagada.
    pub fn retarget(&mut self, old: &VaultPath, new: Option<&VaultPath>, cx: &mut Context<Self>) {
        let inside = format!("{old}/");
        let mut changed = false;
        self.favorites.retain_mut(|favorite| {
            if favorite != old && !favorite.as_str().starts_with(&inside) {
                return true;
            }
            changed = true;
            let rest = &favorite.as_str()[old.as_str().len()..];
            match new.and_then(|new| VaultPath::new(&format!("{new}{rest}")).ok()) {
                Some(path) => {
                    *favorite = path;
                    true
                }
                None => false,
            }
        });
        if changed {
            self.save_favorites(cx);
        }
        let mut session = self.session.clone();
        session
            .folds
            .retarget(old.as_str(), new.map(VaultPath::as_str));
        self.set_session(session, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::AppContext as _;

    fn load_config(json: &str) -> (tempfile::TempDir, VaultConfig) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(CONFIG), json).unwrap();
        let config = load(dir.path(), CONFIG);
        (dir, config)
    }

    #[test]
    fn a_wrong_type_resets_only_that_key() {
        let (dir, config) =
            load_config(r#"{"date_format": 5, "daily_folder": "Diario", "time_format": "HH"}"#);
        assert_eq!(config.date_format, "YYYY-MM-DD");
        assert_eq!(config.daily_folder, "Diario");
        assert_eq!(config.time_format, "HH");
        assert!(!dir.path().join("config.json.bak").exists());
    }

    #[test]
    fn unknown_vault_keys_survive_a_save() {
        let (dir, config) = load_config(r#"{"future": {"a": 1}, "events_folder": "Ev"}"#);
        save(dir.path(), CONFIG, &config);
        let saved: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join(CONFIG)).unwrap()).unwrap();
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
        assert!(!dir.path().join("config.json.bak").exists());
    }

    fn types_file(json: &str) -> (tempfile::TempDir, PropertyTypes) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(TYPES), json).unwrap();
        let types = load(dir.path(), TYPES);
        (dir, types)
    }

    #[test]
    fn types_load_and_save() {
        let (dir, types) = types_file(r#"{"types": {"prazo": "date", "horas": "number"}}"#);
        assert_eq!(types.types["prazo"], PropertyType::Date);
        save(dir.path(), TYPES, &types);
        let saved: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join(TYPES)).unwrap()).unwrap();
        assert_eq!(saved["types"]["horas"], "number");
    }

    #[test]
    fn an_invalid_type_drops_only_its_entry() {
        let (dir, types) = types_file(r#"{"types": {"a": "date", "b": "nope", "c": 3}}"#);
        assert_eq!(types.types.len(), 1);
        assert_eq!(types.types["a"], PropertyType::Date);
        assert!(!dir.path().join("types.json.bak").exists());
    }

    #[test]
    fn unknown_type_file_keys_survive_a_save() {
        let (dir, types) = types_file(r#"{"future": [1], "types": {"a": "text"}}"#);
        save(dir.path(), TYPES, &types);
        let saved: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join(TYPES)).unwrap()).unwrap();
        assert_eq!(saved["future"][0], 1);
    }

    #[gpui_kit::test]
    fn set_type_saves_only_in_a_persisted_vault(cx: &mut gpui_kit::TestAppContext) {
        for persist in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let store = cx.new(|_| VaultStore::default());
            store.update(cx, |store, cx| {
                store.open(root.path(), persist, cx);
                store.set_type("prazo", Some(PropertyType::Date), cx);
                assert_eq!(store.type_of("prazo"), Some(PropertyType::Date));
            });
            assert_eq!(root.path().join(DIR).join(TYPES).exists(), persist);
        }
    }

    #[gpui_kit::test]
    fn workspaces_save_only_in_a_persisted_vault(cx: &mut gpui_kit::TestAppContext) {
        for persist in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let store = cx.new(|_| VaultStore::default());
            store.update(cx, |store, cx| {
                store.open(root.path(), persist, cx);
                store.save_workspace("Escrita", &VaultSession::default(), cx);
                assert_eq!(store.active_workspace(), Some("Escrita"));
                assert!(store.workspaces().contains_key("Escrita"));
            });
            assert_eq!(root.path().join(DIR).join(WORKSPACES).exists(), persist);
        }
    }

    #[gpui_kit::test]
    fn workspaces_json_has_the_documented_format_and_no_history(cx: &mut gpui_kit::TestAppContext) {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join(DIR).join(WORKSPACES);
        let read = || serde_json::from_slice::<Value>(&std::fs::read(&file).unwrap()).unwrap();
        let session = VaultSession {
            panes: vec![crate::settings::PaneSession {
                history: vec![Default::default()],
                history_at: 1,
                ..Default::default()
            }],
            ..Default::default()
        };
        let store = cx.new(|_| VaultStore::default());
        store.update(cx, |store, cx| {
            store.open(root.path(), true, cx);
            store.save_workspace("Escrita", &session, cx);
        });
        let saved = read();
        assert_eq!(saved["active"], "Escrita");
        assert_eq!(
            saved["workspaces"]["Escrita"]["panes"][0]["history"],
            serde_json::json!([])
        );
        store.update(cx, |store, cx| {
            store.set_active_workspace(Some("Nenhum"), cx);
            assert_eq!(store.active_workspace(), Some("Escrita"));
            store.delete_workspace("Nenhum", cx);
            store.delete_workspace("Escrita", cx);
            assert_eq!(store.active_workspace(), None);
        });
        let saved = read();
        assert!(saved["active"].is_null());
        assert!(saved["workspaces"].as_object().unwrap().is_empty());
    }

    #[test]
    fn a_malformed_workspaces_file_goes_to_bak() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(WORKSPACES), "{nope").unwrap();
        let file: WorkspacesFile = load(dir.path(), WORKSPACES);
        assert!(file.workspaces.is_empty());
        assert!(dir.path().join("workspaces.json.bak").exists());
    }
}
