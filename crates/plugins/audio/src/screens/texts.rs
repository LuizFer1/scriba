//! Os textos sobre os modelos e os downloads, iguais em todas as telas.

use gpui_kit::SharedString;
use scriba_shell::i18n::{t, tf};

use crate::labels::time;
use crate::transcribe::{DownloadError, Failure, Library, Model, Stage, Ticket};

const GIGABYTE: u64 = 1_000_000_000;
const MEGABYTE: u64 = 1_000_000;

/// O texto `part` de `model`: `name`, `fit`, `memory`, `time` ou `errors`. Os
/// números são os medidos no protótipo (`docs/plano-0.2.10.md`).
pub(super) fn of(part: &str, model: &Model) -> SharedString {
    t(&format!("transcribe.model.{part}.{}", model.id))
}

/// O nome e para quem serve `model`, para o leitor de tela.
pub(super) fn spoken(model: &Model) -> (SharedString, Option<SharedString>) {
    (of("name", model), Some(of("fit", model)))
}

/// `335 MB` ou `1,4 GB`, em milhares, como a página do modelo mostra.
pub(super) fn size(bytes: u64) -> String {
    let megabytes = (bytes + MEGABYTE / 2) / MEGABYTE;
    if megabytes < 1000 {
        return format!("{megabytes} MB");
    }
    let text = format!("{:.1} GB", bytes as f64 / GIGABYTE as f64);
    text.replace('.', &t("settings.decimal_separator"))
}

/// Como [`size`], sem dizer mais do que há.
pub(super) fn at_most(bytes: u64) -> String {
    let step = if bytes < GIGABYTE {
        MEGABYTE
    } else {
        GIGABYTE / 10
    };
    size(bytes / step * step)
}

/// Como [`size`], sem dizer menos do que é preciso.
fn at_least(bytes: u64) -> String {
    let step = if bytes < GIGABYTE {
        MEGABYTE
    } else {
        GIGABYTE / 10
    };
    size(bytes.div_ceil(step) * step)
}

/// `134 de 335 MB`; se o total é em GB, cada um com a unidade dele.
pub(super) fn so_far(received: u64, total: u64) -> SharedString {
    let part = if total < GIGABYTE {
        (received / MEGABYTE).to_string()
    } else {
        at_most(received)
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
    let missing = at_least(missing);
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

/// Por que `ticket` parou, ou até onde ele foi.
pub(super) fn stopped(ticket: &Ticket) -> SharedString {
    match &ticket.stage {
        Stage::Stopped(Some(reason)) if ticket.text.is_empty() => failure(reason),
        Stage::Waiting => tf("transcribe.missing", &[("name", &of("name", ticket.model))]),
        _ => until("transcribe.stopped", ticket),
    }
}

/// O texto `key`, com até onde `ticket` foi.
pub(super) fn until(key: &str, ticket: &Ticket) -> SharedString {
    let args = [("heard", time(ticket.heard)), ("total", time(ticket.total))];
    let args = args.each_ref().map(|(name, value)| (*name, value.as_str()));
    tf(key, &args)
}

/// Por que uma transcrição parou sem texto nenhum.
fn failure(failure: &Failure) -> SharedString {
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
    use super::{at_most, fraction, no_space, percent, size, so_far};
    use crate::testing::model;
    use scriba_shell::i18n::{self, Lang};

    #[test]
    fn sizes_read_like_the_canvas() {
        i18n::add(crate::PLUGIN.locales);
        i18n::set_language(Lang::PtBr);
        assert_eq!(size(334_728_224), "335 MB");
        assert_eq!(size(999_600_000), "1,0 GB");
        assert_eq!(so_far(134_900_000, 334_728_224), "134 de 335 MB");
        assert_eq!(so_far(334_700_000, 334_728_224), "334 de 335 MB");
        let precise = 1_404_711_296;
        assert_eq!(size(precise), "1,4 GB");
        assert_eq!(so_far(562_000_000, precise), "562 MB de 1,4 GB");
        assert_eq!(so_far(1_399_000_000, precise), "1,3 GB de 1,4 GB");
        assert_eq!(at_most(1_790_000_000), "1,7 GB");
        let missing = no_space(619_100_000, Some("C:".to_owned()));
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
