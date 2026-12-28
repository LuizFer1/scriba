//! Os textos sobre os modelos e os downloads, iguais em todas as telas.

use gpui_kit::SharedString;
use scriba_shell::i18n::{t, tf};

use crate::transcribe::{DownloadError, Failure, Library, Model};

const GIGABYTE: u64 = 1_000_000_000;
const MEGABYTE: u64 = 1_000_000;

/// O texto `part` de `model`: `name`, `fit`, `memory`, `time` ou `errors`. Os
/// números são os medidos no protótipo (`docs/plano-0.2.10.md`).
pub(super) fn of(part: &str, model: &Model) -> SharedString {
    t(&format!("transcribe.model.{part}.{}", model.id))
}

/// `335 MB` ou `1,4 GB`, em milhares, como a página do modelo mostra.
pub(super) fn size(bytes: u64) -> String {
    if bytes < GIGABYTE {
        return format!("{} MB", megabytes(bytes));
    }
    let text = format!("{:.1} GB", bytes as f64 / GIGABYTE as f64);
    text.replace('.', &t("settings.decimal_separator"))
}

fn megabytes(bytes: u64) -> u64 {
    (bytes + MEGABYTE / 2) / MEGABYTE
}

/// `134 de 335 MB`; se o total é em GB, cada um com a unidade dele.
pub(super) fn so_far(received: u64, total: u64) -> SharedString {
    let part = if total < GIGABYTE {
        megabytes(received).to_string()
    } else {
        size(received)
    };
    let args = [("part", part.as_str()), ("total", &size(total))];
    tf("transcribe.so_far", &args)
}

/// De 0 a 1.
pub(super) fn fraction(received: u64, model: &Model) -> f32 {
    (received as f64 / model.bytes.max(1) as f64).min(1.) as f32
}

/// `40%`. Só chega a 100 quando acaba.
pub(super) fn percent(fraction: f32) -> String {
    format!("{}%", (fraction * 100.).min(99.) as u8)
}

/// O que deu errado ao baixar `model`.
pub(super) fn problem(error: DownloadError, model: &Model, library: &Library) -> SharedString {
    match error {
        DownloadError::Stopped | DownloadError::Interrupted => {
            let received = model.received(library.folder());
            let so_far = so_far(received, model.bytes);
            tf("transcribe.download.interrupted", &[("so_far", &so_far)])
        }
        DownloadError::NoSpace { missing } => no_space(missing, disk(library)),
        DownloadError::Damaged => t("transcribe.download.damaged"),
        DownloadError::Busy => t("transcribe.download.busy"),
        DownloadError::Disk(_) => t("transcribe.download.disk"),
    }
}

fn no_space(missing: u64, disk: Option<String>) -> SharedString {
    // Arredondado para baixo, faltar menos de meio MB viraria "0 MB".
    let missing = size(missing.max(MEGABYTE));
    match disk {
        Some(disk) => {
            let args = [("size", missing.as_str()), ("disk", &disk)];
            tf("transcribe.download.no_space_on", &args)
        }
        None => tf("transcribe.download.no_space", &[("size", &missing)]),
    }
}

/// A letra do disco dos modelos, no Windows.
fn disk(library: &Library) -> Option<String> {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(prefix)) = library.folder().components().next() else {
        return None;
    };
    match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            Some(format!("{}:", char::from(letter)))
        }
        _ => None,
    }
}

/// Por que uma transcrição parou sem texto nenhum.
pub(super) fn failure(failure: &Failure) -> SharedString {
    t(match failure {
        Failure::Audio(_) => "transcribe.failed.audio",
        Failure::Model(_) => "transcribe.failed.model",
        Failure::Machine => "transcribe.no_avx2",
        Failure::Engine(_) | Failure::Lost => "transcribe.failed.other",
    })
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use super::{fraction, no_space, percent, size, so_far};
    use crate::testing::model;
    use scriba_shell::i18n::{self, Lang};

    #[test]
    fn sizes_read_like_the_canvas() {
        i18n::add(crate::PLUGIN.locales);
        i18n::set_language(Lang::PtBr);
        assert_eq!(size(334_728_224), "335 MB");
        assert_eq!(so_far(133_900_000, 334_728_224), "134 de 335 MB");
        let precise = 1_404_711_296;
        assert_eq!(size(precise), "1,4 GB");
        assert_eq!(so_far(562_000_000, precise), "562 MB de 1,4 GB");
        let missing = no_space(620_000_000, Some("C:".to_owned()));
        assert_eq!(missing, "Faltam 620 MB no disco C: para este modelo.");
        assert_eq!(no_space(3, None), "Faltam 1 MB no disco para este modelo.");
    }

    #[test]
    fn a_download_only_says_a_hundred_when_it_ends() {
        let model = model("light", &[0; 1000]);
        assert_eq!(percent(fraction(400, &model)), "40%");
        assert_eq!(percent(fraction(999, &model)), "99%");
        assert_eq!(percent(fraction(1000, &model)), "99%");
    }
}
