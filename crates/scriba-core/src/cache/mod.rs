//! Cache persistente do índice (D2, D40): o que foi lido de cada arquivo, para
//! abrir um vault grande sem ler tudo de novo.
//!
//! É descartável e fica fora do vault. Guarda só o que está nos arquivos: links,
//! tags e busca são montados a partir do texto guardado, então abrir com ou sem
//! cache dá o mesmo resultado, e mudar a extração não deixa dado velho. Um
//! cache estragado, de outra versão ou impossível de gravar é apagado ou
//! ignorado, e o vault é lido dos arquivos.

mod store;

#[cfg(test)]
mod tests;

use crate::links::{NoteData, extract};
use crate::search::Prepared;
use crate::vault::VaultPath;

pub use store::{Cache, Row, Writer};

/// `work` sobre cada item, em várias threads, na ordem dos itens.
pub fn parallel_map<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = threads.min(8);
    // Abaixo disto criar threads custa mais do que o trabalho.
    if threads < 2 || items.len() < 64 {
        return items.iter().map(work).collect();
    }
    let chunk = items.len().div_ceil(threads);
    let work = &work;
    std::thread::scope(|scope| {
        let running: Vec<_> = items
            .chunks(chunk)
            .map(|part| scope.spawn(move || part.iter().map(work).collect::<Vec<R>>()))
            .collect();
        running
            .into_iter()
            .flat_map(|part| {
                part.join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    })
}

/// Extrai e prepara várias notas em paralelo, para
/// [`crate::links::LinkIndex::update_all`] e
/// [`crate::search::SearchIndex::insert`].
pub fn extract_all(notes: &[(VaultPath, String)]) -> Vec<(NoteData, Prepared)> {
    parallel_map(notes, |(path, content)| {
        let data = extract(content);
        let search = Prepared::new(path, content.clone(), &data.all_tags());
        (data, search)
    })
}
