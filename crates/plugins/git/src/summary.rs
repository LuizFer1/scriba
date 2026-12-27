//! O que o painel e a barra de status dizem de um repositório lido, sem janela.

use gpui_kit::assets::IconName;
use jiff::Zoned;
use scriba_shell::i18n::{t, tf};
use scriba_shell::ui::time::when_label;

use crate::{ChangeKind, Changed, Status, Step, Stop};

/// O que a barra de status mostra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Badge {
    UpToDate,
    Pending(usize),
    Syncing,
    Conflicts(usize),
}

pub(crate) fn badge(status: &Status, step: Option<Step>, stop: Option<&Stop>) -> Badge {
    let conflicts = match stop {
        Some(Stop::Conflicts(conflicts)) => conflicts.len(),
        _ => 0,
    };
    match (step, conflicts, pending(status)) {
        (Some(_), ..) => Badge::Syncing,
        (None, 0, 0) => Badge::UpToDate,
        (None, 0, count) => Badge::Pending(count),
        (None, count, _) => Badge::Conflicts(count),
    }
}

/// As mudanças por guardar ou, sem nenhuma, os envios que faltam.
fn pending(status: &Status) -> usize {
    match (status.changes.len(), &status.remote) {
        (0, Some(_)) => status.ahead as usize,
        (changes, _) => changes,
    }
}

impl Badge {
    pub(crate) fn text(self) -> String {
        match self {
            Self::UpToDate => t("git.status.up_to_date").to_string(),
            Self::Pending(count) => {
                tf("git.status.pending", &[("count", &count.to_string())]).to_string()
            }
            Self::Syncing => t("git.status.syncing").to_string(),
            Self::Conflicts(count) => counted("git.conflicts", count),
        }
    }
}

/// `chave.one` ou `chave.other`, com o número.
fn counted(key: &str, count: usize) -> String {
    let form = if count == 1 { "one" } else { "other" };
    tf(&format!("{key}.{form}"), &[("count", &count.to_string())]).to_string()
}

/// O botão do topo do painel e a linha abaixo dele.
#[derive(Debug, PartialEq)]
pub(crate) struct Summary {
    /// Nomeia o estado, também para os testes.
    pub state: &'static str,
    pub label: String,
    pub icon: IconName,
    /// Botão cheio; senão, contornado.
    pub primary: bool,
    pub line_icon: IconName,
    pub line: String,
}

pub(crate) fn summary(
    status: &Status,
    step: Option<Step>,
    stop: Option<&Stop>,
    last: Option<&Zoned>,
    now: &Zoned,
) -> Summary {
    let button = |state, label: &str, icon, primary, line_icon, line| Summary {
        state,
        label: t(label).to_string(),
        icon,
        primary,
        line_icon,
        line,
    };
    let sync = |state, primary, line_icon, line| {
        let icon = IconName::RefreshCw;
        button(state, "git.sync_now", icon, primary, line_icon, line)
    };
    if let Some(step) = step {
        let (label, line) = progress(step);
        return button(
            "git-state-syncing",
            label,
            IconName::RefreshCw,
            false,
            IconName::Clock,
            line,
        );
    }
    let count = pending(status);
    match badge(status, None, stop) {
        Badge::Conflicts(conflicts) => sync(
            "git-state-conflicts",
            true,
            IconName::TriangleAlert,
            counted("git.conflicts", conflicts),
        ),
        _ if status.remote.is_none() => {
            let line = match count {
                0 => t("git.only_here").to_string(),
                _ => counted("git.to_save", count),
            };
            let (icon, line_icon) = (IconName::Check, IconName::CloudOff);
            button(
                "git-state-no-remote",
                "git.save_now",
                icon,
                true,
                line_icon,
                line,
            )
        }
        Badge::Pending(_) => {
            let line = match status.changes.len() {
                0 => t("git.saved_to_send").to_string(),
                changes => counted("git.to_send", changes),
            };
            let line = with_last(line, last, now);
            sync("git-state-pending", true, IconName::Clock, line)
        }
        _ => {
            let line = with_last(t("git.all_sent").to_string(), last, now);
            sync("git-state-up-to-date", false, IconName::Check, line)
        }
    }
}

/// O rótulo do botão parado e o que está acontecendo.
fn progress(step: Step) -> (&'static str, String) {
    let (label, line) = match step {
        Step::Saving => ("git.saving", "git.saving_line"),
        Step::Receiving { saved: 0 } => ("git.receiving", "git.receiving_line"),
        Step::Receiving { saved } => return ("git.receiving", counted("git.saved", saved)),
        Step::Sending => ("git.sending", "git.sending_line"),
    };
    (label, t(line).to_string())
}

/// Acrescenta quando foi a última sincronização, se houve uma.
fn with_last(line: String, last: Option<&Zoned>, now: &Zoned) -> String {
    let Some(last) = last else {
        return line;
    };
    let when = when_label(last.datetime(), now);
    format!("{line} {}", tf("git.last_time", &[("when", &when)]))
}

/// Uma linha da lista de alterações.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    Note(Changed),
    /// Tudo o que mudou em pastas com ponto, numa linha só.
    Settings,
}

pub(crate) fn rows(status: &Status) -> Vec<Row> {
    let notes = status.changes.iter().filter(|change| !change.is_settings());
    let mut rows: Vec<Row> = notes.cloned().map(Row::Note).collect();
    if rows.len() < status.changes.len() {
        rows.push(Row::Settings);
    }
    rows
}

/// A chave da etiqueta de uma mudança.
pub(crate) fn kind_key(kind: &ChangeKind) -> &'static str {
    match kind {
        ChangeKind::Edited => "git.kind.edited",
        ChangeKind::New => "git.kind.new",
        ChangeKind::Deleted => "git.kind.deleted",
        ChangeKind::Renamed { .. } => "git.kind.renamed",
    }
}

#[cfg(test)]
mod tests {
    use jiff::Zoned;
    use scriba_core::vault::VaultPath;
    use scriba_shell::i18n::{self, Lang};

    use super::{Badge, Row, badge, rows, summary};
    use crate::{ChangeKind, Changed, Status, Step, Stop};

    fn status(remote: bool, ahead: u32, paths: &[&str]) -> Status {
        let changes = paths.iter().map(|path| Changed {
            path: VaultPath::new(path).unwrap(),
            kind: ChangeKind::Edited,
        });
        Status {
            remote: remote.then(|| "git@exemplo.org:notas.git".to_owned()),
            ahead,
            changes: changes.collect(),
            ..Status::default()
        }
    }

    fn now() -> Zoned {
        "2026-12-22T15:00:00+00:00[UTC]".parse().unwrap()
    }

    fn said(status: &Status, step: Option<Step>, last: Option<&Zoned>) -> (String, String) {
        let summary = summary(status, step, None, last, &now());
        (summary.label, summary.line)
    }

    fn texts(label: &str, line: &str) -> (String, String) {
        (label.to_owned(), line.to_owned())
    }

    #[test]
    fn each_state_says_its_text() {
        i18n::add(crate::PLUGIN.locales);
        i18n::set_language(Lang::PtBr);
        let last: Zoned = "2026-12-22T14:02:00+00:00[UTC]".parse().unwrap();
        let four = status(true, 0, &["a.md", "b.md", "c.md", "d.md"]);
        let clean = status(true, 0, &[]);
        assert_eq!(
            said(&four, None, Some(&last)),
            texts(
                "Sincronizar agora",
                "4 notas para enviar. Última vez hoje, 14:02."
            )
        );
        assert_eq!(
            said(&clean, None, None),
            texts("Sincronizar agora", "Tudo enviado.")
        );
        assert_eq!(
            said(&status(false, 0, &[]), None, None),
            texts("Guardar agora", "Guardado só neste computador.")
        );
        assert_eq!(
            said(&clean, Some(Step::Receiving { saved: 4 }), None),
            texts(
                "Recebendo…",
                "Guardou 4 notas. Agora recebendo as mudanças de lá."
            )
        );
    }

    #[test]
    fn the_bar_counts_what_is_left() {
        i18n::add(crate::PLUGIN.locales);
        i18n::set_language(Lang::PtBr);
        let conflicts = Stop::Conflicts(Vec::new());
        let of = |status: &Status| badge(status, None, Some(&conflicts)).text();
        assert_eq!(of(&status(true, 0, &[])), "Em dia");
        assert_eq!(of(&status(true, 2, &[])), "2 para enviar");
        // Sem endereço, o que já foi guardado não falta enviar.
        assert_eq!(of(&status(false, 2, &[])), "Em dia");
        assert_eq!(Badge::Conflicts(1).text(), "1 nota em conflito");
        assert_eq!(Badge::Syncing.text(), "Sincronizando…");
    }

    #[test]
    fn hidden_folders_share_one_row() {
        let changed = status(
            true,
            0,
            &[".scriba/config.json", ".scriba/types.json", "a.md"],
        );
        let rows = rows(&changed);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows.last(), Some(&Row::Settings));
    }
}
