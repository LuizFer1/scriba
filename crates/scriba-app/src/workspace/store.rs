//! O que é do vault e não é nota: fica em `<vault>/.scriba/` (D21). São as abas
//! abertas, os favoritos e onde estão as notas diárias e os modelos.
//!
//! Um vault aberto só para ver um arquivo (avulso) não ganha a pasta: tudo vale
//! só enquanto o app está aberto.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

use gpui_kit::{Context, Task};
use scriba_core::vault::VaultPath;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::settings::VaultSession;

pub const DIR: &str = ".scriba";
const CONFIG: &str = "config.json";
const FAVORITES: &str = "favorites.json";
const SESSION: &str = "session.json";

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
    pub daily_folder: String,
    /// Nome do arquivo (`YYYY`, `MM`, `DD`...); `/` cria subpastas.
    pub daily_format: String,
    /// Modelo da nota diária, relativo ao vault; vazio é uma nota em branco.
    pub daily_template: String,
    pub templates_folder: String,
    #[serde(flatten)]
    pub unknown: Map<String, Value>,
}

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
    /// Chaves de `favorites.json` que esta versão não conhece.
    unknown_favorites: Map<String, Value>,
    session_changed: bool,
    pending: Option<Task<()>>,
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
    }
}
