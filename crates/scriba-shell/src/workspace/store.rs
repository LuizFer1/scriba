//! O que é do vault e não é nota: fica em `<vault>/.scriba/` (D21). São as abas
//! abertas, os favoritos e onde estão as notas diárias e os modelos.
//!
//! Um vault aberto só para ver um arquivo (avulso) não ganha a pasta: tudo vale
//! só enquanto o app está aberto.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::{Context, Task};
use scriba_core::frontmatter::PropertyType;
use scriba_core::vault::{TreeSort, VaultPath};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use super::workspaces::{WorkspacesFile, snapshot};
use crate::settings::{VaultSession, lenient_map};

pub use scriba_core::vault::VaultConfig;
use scriba_core::vault::{CONFIG_FILE as CONFIG, SCRIBA_DIR, path_inside};

pub const DIR: &str = SCRIBA_DIR;
const FAVORITES: &str = "favorites.json";
const SESSION: &str = "session.json";
const TYPES: &str = "types.json";
const WORKSPACES: &str = "workspaces.json";

/// Espera antes de gravar, para juntar mudanças seguidas.
const DELAY: Duration = Duration::from_millis(400);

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

/// `<root>/.scriba/<name>`, se não leva para fora do vault.
fn file(root: &Path, name: &str) -> std::io::Result<PathBuf> {
    path_inside(root, Path::new(DIR).join(name))
}

/// Um arquivo ilegível é guardado ao lado antes de se voltar ao padrão.
fn load<T: DeserializeOwned + Default>(root: &Path, name: &str) -> T {
    let Ok(bytes) = file(root, name).and_then(std::fs::read) else {
        return T::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|error| {
        eprintln!("scriba: {DIR}/{name} ilegível: {error}");
        let copy = file(root, &format!("{name}.bak"));
        let _ = copy.and_then(|copy| std::fs::write(copy, &bytes));
        T::default()
    })
}

fn save<T: Serialize>(root: &Path, name: &str, value: &T) {
    let result = serde_json::to_vec_pretty(value)
        .map_err(std::io::Error::from)
        .and_then(|bytes| {
            let path = file(root, name)?;
            std::fs::create_dir_all(root.join(DIR))?;
            scriba_core::atomic::write_atomic(&path, &bytes)
        });
    if let Err(error) = result {
        eprintln!("scriba: não foi possível gravar {name}: {error}");
    }
}

#[derive(Default)]
pub struct VaultStore {
    /// A raiz do vault aberto.
    root: Option<PathBuf>,
    /// Se grava em `.scriba/`.
    persist: bool,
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
    saved_config(root).tree_sort
}

/// A configuração gravada de um vault que não está aberto.
pub(super) fn saved_config(root: &Path) -> VaultConfig {
    load(root, CONFIG)
}

impl VaultStore {
    /// Carrega o que houver em `root`. `persist` falso nunca grava.
    pub fn open(&mut self, root: &Path, persist: bool, cx: &mut Context<Self>) {
        self.close(cx);
        self.read_shared(root);
        self.session = load(root, SESSION);
        self.root = Some(root.to_owned());
        self.persist = persist;
        cx.notify();
    }

    /// Relê o que vale em todos os computadores, mudado por fora. A sessão é
    /// deste e fica como está.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.root.clone() else {
            return;
        };
        self.read_shared(&root);
        cx.notify();
    }

    fn read_shared(&mut self, root: &Path) {
        self.config = load(root, CONFIG);
        let favorites: Favorites = load(root, FAVORITES);
        self.favorites = favorites
            .notes
            .iter()
            .filter_map(|path| VaultPath::new(path).ok())
            .collect();
        self.unknown_favorites = favorites.unknown;
        self.types = load(root, TYPES);
        self.workspaces = load(root, WORKSPACES);
    }

    /// A raiz do vault aberto; `None` sem vault.
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    /// Se o vault grava `.scriba/` (falso no vault avulso).
    pub fn is_persisted(&self) -> bool {
        self.persist
    }

    /// A raiz, se o vault grava `.scriba/`.
    fn persisted(&self) -> Option<&Path> {
        self.root().filter(|_| self.persist)
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.flush();
        *self = Self::default();
        cx.notify();
    }

    /// Se a sessão deste vault já foi gravada alguma vez.
    pub fn has_session(&self) -> bool {
        self.persisted()
            .is_some_and(|root| root.join(DIR).join(SESSION).is_file())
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
            && let Some(root) = self.persisted()
        {
            save(root, SESSION, &self.session);
        }
    }

    pub fn config(&self) -> &VaultConfig {
        &self.config
    }

    pub fn update_config(&mut self, change: impl FnOnce(&mut VaultConfig), cx: &mut Context<Self>) {
        let before = self.config.clone();
        change(&mut self.config);
        if self.config != before {
            if let Some(root) = self.persisted() {
                save(root, CONFIG, &self.config);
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
        if let Some(root) = self.persisted() {
            save(root, TYPES, &self.types);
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
        if let Some(root) = self.persisted() {
            save(root, WORKSPACES, &self.workspaces);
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
        if let Some(root) = self.persisted() {
            let favorites = Favorites {
                notes: self.favorites.iter().map(ToString::to_string).collect(),
                unknown: self.unknown_favorites.clone(),
            };
            save(root, FAVORITES, &favorites);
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
        let new = new.map(VaultPath::as_str);
        session.folds.retarget(old.as_str(), new);
        session.recent.retarget(old.as_str(), new);
        self.set_session(session, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::AppContext as _;

    fn types_file(json: &str) -> (tempfile::TempDir, PropertyTypes) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join(DIR)).unwrap();
        std::fs::write(dir.path().join(DIR).join(TYPES), json).unwrap();
        let types = load(dir.path(), TYPES);
        (dir, types)
    }

    #[test]
    fn types_load_and_save() {
        let (dir, types) = types_file(r#"{"types": {"prazo": "date", "horas": "number"}}"#);
        assert_eq!(types.types["prazo"], PropertyType::Date);
        save(dir.path(), TYPES, &types);
        let saved: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join(DIR).join(TYPES)).unwrap())
                .unwrap();
        assert_eq!(saved["types"]["horas"], "number");
    }

    #[test]
    fn an_invalid_type_drops_only_its_entry() {
        let (dir, types) = types_file(r#"{"types": {"a": "date", "b": "nope", "c": 3}}"#);
        assert_eq!(types.types.len(), 1);
        assert_eq!(types.types["a"], PropertyType::Date);
        assert!(!dir.path().join(DIR).join("types.json.bak").exists());
    }

    #[test]
    fn unknown_type_file_keys_survive_a_save() {
        let (dir, types) = types_file(r#"{"future": [1], "types": {"a": "text"}}"#);
        save(dir.path(), TYPES, &types);
        let saved: Value =
            serde_json::from_slice(&std::fs::read(dir.path().join(DIR).join(TYPES)).unwrap())
                .unwrap();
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
        std::fs::create_dir(dir.path().join(DIR)).unwrap();
        std::fs::write(dir.path().join(DIR).join(WORKSPACES), "{nope").unwrap();
        let file: WorkspacesFile = load(dir.path(), WORKSPACES);
        assert!(file.workspaces.is_empty());
        assert!(dir.path().join(DIR).join("workspaces.json.bak").exists());
    }
    #[cfg(unix)]
    #[test]
    fn a_link_to_outside_is_neither_read_nor_written() {
        let root = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let secret = outside.path().join("segredo.json");
        std::fs::write(&secret, r#"{"types": {"a": "date"}, "senha": 1}"#).unwrap();
        std::fs::create_dir(root.path().join(DIR)).unwrap();
        std::os::unix::fs::symlink(&secret, root.path().join(DIR).join(TYPES)).unwrap();
        let types: PropertyTypes = load(root.path(), TYPES);
        assert!(types.types.is_empty() && types.unknown.is_empty());
        save(root.path(), TYPES, &types);
        assert!(std::fs::read_to_string(&secret).unwrap().contains("senha"));
    }
}
