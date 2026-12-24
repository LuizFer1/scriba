//! Ids curtos gravados nos arquivos.

use std::collections::HashSet;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};

const ID_ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

fn id_from(mut bits: u64) -> String {
    (0..6)
        .map(|_| {
            let c = ID_ALPHABET[(bits % 36) as usize];
            bits /= 36;
            char::from(c)
        })
        .collect()
}

fn unused_id(existing: &HashSet<String>, mut random: impl FnMut() -> u64) -> String {
    loop {
        let id = id_from(random());
        if !existing.contains(&id) {
            return id;
        }
    }
}

/// `id` novo de 6 caracteres `[a-z0-9]`, fora de `existing`.
pub fn new_id(existing: &HashSet<String>) -> String {
    // `RandomState` tem chave aleatória: dispensa um crate só para isso.
    let state = RandomState::new();
    let mut counter = 0u64;
    unused_id(existing, move || {
        counter += 1;
        let mut hasher = state.build_hasher();
        hasher.write_u64(counter);
        hasher.finish()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_short_and_avoid_collisions() {
        let id = new_id(&HashSet::new());
        assert_eq!(id.len(), 6);
        assert!(id.bytes().all(|b| ID_ALPHABET.contains(&b)));

        let existing = HashSet::from([id_from(1), id_from(2)]);
        let mut values = [1, 2, 3].into_iter();
        let fresh = unused_id(&existing, || values.next().unwrap_or(4));
        assert_eq!(fresh, id_from(3));
    }
}
