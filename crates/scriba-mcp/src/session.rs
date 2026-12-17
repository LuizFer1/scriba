//! Índice por vault: montado na primeira chamada e conferido contra o disco
//! antes de cada uso. O servidor nunca grava no cache (M5).

use std::collections::HashSet;
use std::path::Path;

use scriba_core::cache::Cache;
use scriba_core::index::{IndexData, Scope, first_read_readonly, scan};

use crate::Server;

impl Server {
    /// O índice de `root`, em dia com o disco.
    pub fn index(&mut self, root: &Path) -> &IndexData {
        if !self.indexes.contains_key(root) {
            let cache = self
                .host
                .index_cache(root)
                .and_then(|file| Cache::open_read_only(&file));
            self.indexes
                .insert(root.to_path_buf(), first_read_readonly(root, cache, false));
        }
        let data = self.indexes.entry(root.to_path_buf()).or_default();
        let delta = scan(root, &Scope::All, data.known_in(&Scope::All), false);
        data.apply(delta, &HashSet::new());
        data
    }
}
