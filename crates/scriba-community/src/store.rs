//! O que um plugin guarda: um arquivo só dele, com teto de tamanho.

use std::collections::BTreeMap;
use std::path::PathBuf;

use scriba_core::atomic::write_atomic;
use scriba_plugin_api::{Error, ErrorKind};
use serde_json::Value;

const SIZE: usize = 1 << 20;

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
