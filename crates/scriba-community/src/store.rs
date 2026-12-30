//! O que um plugin guarda: um arquivo só dele, com teto de tamanho.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use scriba_core::atomic::write_atomic;
use scriba_plugin_api::{Error, ErrorKind};
use serde_json::Value;

const SIZE: usize = 1 << 20;

/// Um por vez: ao recarregar um plugin, a versão que sai e a que chega podem
/// gravar o mesmo arquivo.
static WRITING: Mutex<()> = Mutex::new(());

pub struct Store {
    file: PathBuf,
    /// Lido no primeiro pedido.
    values: Option<BTreeMap<String, Value>>,
}

impl Store {
    pub fn new(file: PathBuf) -> Self {
        Self { file, values: None }
    }

    pub fn get(&mut self, key: &str) -> Value {
        self.values().get(key).cloned().unwrap_or_default()
    }

    /// Um valor nulo apaga.
    pub fn set(&mut self, key: String, value: Value) -> Result<(), Error> {
        let mut next = self.values().clone();
        if value.is_null() {
            next.remove(&key);
        } else {
            next.insert(key, value);
        }
        let bytes = serde_json::to_vec(&next)?;
        if bytes.len() > SIZE {
            return Err(Error::new(ErrorKind::TooLarge, "1 MB"));
        }
        let _turn = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
        let folder = self.file.parent().map_or(Ok(()), std::fs::create_dir_all);
        folder
            .and_then(|()| write_atomic(&self.file, &bytes))
            .map_err(|error| Error::from(error.to_string()))?;
        self.values = Some(next);
        Ok(())
    }

    fn values(&mut self) -> &BTreeMap<String, Value> {
        self.values.get_or_insert_with(|| {
            let bytes = std::fs::read(&self.file).unwrap_or_default();
            serde_json::from_slice(&bytes).unwrap_or_default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ao recarregar, a versão que sai ainda termina o que fazia quando a nova já
    /// começou.
    #[test]
    fn two_versions_of_a_plugin_can_write_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.json");
        std::thread::scope(|scope| {
            for version in ["old", "new"] {
                let mut store = Store::new(file.clone());
                scope.spawn(move || {
                    for turn in 0..100 {
                        store.set(version.to_owned(), turn.into()).unwrap();
                    }
                });
            }
        });
    }
}
