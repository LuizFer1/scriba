//! Como um áudio é chamado e como os tempos são escritos, nos tocadores, na
//! barra de status e nos avisos.

use std::time::Duration;

use gpui_kit::FontFeatures;
use scriba_core::vault::VaultPath;

/// O rótulo ou o nome do arquivo. O FLAC, que o Scriba grava, sem a extensão.
pub(crate) fn name(target: &str, label: &str) -> String {
    if !label.is_empty() {
        return label.to_owned();
    }
    let file = file_name(target);
    match file.rsplit_once('.') {
        Some((stem, extension)) if extension.eq_ignore_ascii_case("flac") => stem.to_owned(),
        _ => file.to_owned(),
    }
}

/// O nome de `file` como o tocador o mostra.
pub(crate) fn audio_name(file: &VaultPath) -> String {
    name(file.as_str(), "")
}

pub(crate) fn file_name(target: &str) -> &str {
    target.rsplit('/').next().unwrap_or(target)
}

/// `m:ss`, e `h:mm:ss` a partir de uma hora.
pub(crate) fn time(duration: Duration) -> String {
    let seconds = duration.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours == 0 {
        format!("{minutes}:{seconds:02}")
    } else {
        format!("{hours}:{minutes:02}:{seconds:02}")
    }
}

/// O tempo de uma gravação: `02:14`, e `1:02:14` a partir de uma hora.
pub(crate) fn clock_time(duration: Duration) -> String {
    let seconds = duration.as_secs();
    if seconds < 3600 {
        format!("{:02}:{:02}", seconds / 60, seconds % 60)
    } else {
        time(duration)
    }
}

/// `12 min 40 s`.
pub(crate) fn spelled(duration: Duration) -> String {
    let seconds = duration.as_secs();
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, seconds) => format!("{seconds} s"),
        (0, minutes, 0) => format!("{minutes} min"),
        (0, minutes, seconds) => format!("{minutes} min {seconds} s"),
        (hours, minutes, _) => format!("{hours} h {minutes} min"),
    }
}

/// Algarismos da mesma largura, para o tempo não tremer.
pub(crate) fn tabular() -> FontFeatures {
    FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
}

#[cfg(test)]
mod tests {
    // Sem `*`: o `test` do GPUI tomaria o lugar do padrão.
    use super::{Duration, clock_time, name, spelled, time};

    #[test]
    fn times_and_names_read_like_the_canvas() {
        let at = |seconds| time(Duration::from_secs(seconds));
        assert_eq!(at(0), "0:00");
        assert_eq!(at(2530), "42:10");
        assert_eq!(at(3723), "1:02:03");
        assert_eq!(name("a/Gravação 14.30.flac", ""), "Gravação 14.30");
        assert_eq!(name("Entrevista.mp3", ""), "Entrevista.mp3");
        assert_eq!(name("Entrevista.mp3", "Ana"), "Ana");
    }

    #[test]
    fn a_recording_reads_like_the_canvas() {
        let lasting = Duration::from_secs;
        assert_eq!(clock_time(lasting(134)), "02:14");
        assert_eq!(clock_time(lasting(3723)), "1:02:03");
        assert_eq!(spelled(lasting(760)), "12 min 40 s");
        assert_eq!(spelled(lasting(40)), "40 s");
        assert_eq!(spelled(lasting(600)), "10 min");
    }
}
