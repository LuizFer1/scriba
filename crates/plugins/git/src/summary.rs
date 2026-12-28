//! O que o painel e a barra de status dizem de um repositório lido, sem janela.

use gpui_kit::assets::IconName;
use jiff::Zoned;
use scriba_shell::i18n::{t, tf};
use scriba_shell::ui::time::when_label;

use crate::{ChangeKind, Changed, Status, Step, Stop, warnings};

/// O que a barra de status mostra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Badge {
    UpToDate,
    Pending(usize),
    /// Sem endereço: tudo guardado, ou o que falta guardar.
    Saved,
    ToSave(usize),
    /// A última sincronização parou, sem nada daqui por enviar.
    Stopped,
    Syncing,
    Conflicts(usize),
}

pub(crate) fn badge(status: &Status, step: Option<Step>, stop: Option<&Stop>) -> Badge {
    if step.is_some() {
        return Badge::Syncing;
    }
    if let Some(Stop::Conflicts(conflicts)) = stop
        && !conflicts.is_empty()
    {
        return Badge::Conflicts(conflicts.len());
    }
    match (status.remote.is_some(), pending(status)) {
        (false, 0) => Badge::Saved,
        (false, count) => Badge::ToSave(count),
        (true, 0) if matches!(stop, Some(Stop::OtherHistory | Stop::Error(_))) => Badge::Stopped,
        (true, 0) => Badge::UpToDate,
        (true, count) => Badge::Pending(count),
    }
}

/// Os arquivos por guardar e os guardados por enviar, cada um uma vez.
fn pending(status: &Status) -> usize {
    let saved = status.unsent.iter();
    status.changes.len() + saved.filter(|path| status.kind(path).is_none()).count()
}

impl Badge {
    pub(crate) fn text(self) -> String {
        let left = |key, count: usize| tf(key, &[("count", &count.to_string())]).to_string();
        match self {
            Self::UpToDate => t("git.status.up_to_date").to_string(),
            Self::Pending(count) => left("git.status.pending", count),
            Self::Saved => t("git.status.saved").to_string(),
            Self::ToSave(count) => left("git.status.to_save", count),
            Self::Stopped => t("git.status.stopped").to_string(),
            Self::Syncing => t("git.status.syncing").to_string(),
            Self::Conflicts(count) => counted("git.conflicts", count),
        }
    }
}

/// `chave.one` ou `chave.other`, com o número.
pub(crate) fn counted(key: &str, count: usize) -> String {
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
    let save = |line| {
        button(
            "git-state-no-remote",
            "git.save_now",
            IconName::Check,
            true,
            IconName::CloudOff,
            line,
        )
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
    match badge(status, None, stop) {
        Badge::Conflicts(conflicts) => sync(
            "git-state-conflicts",
            true,
            IconName::TriangleAlert,
            format!("{}.", counted("git.conflicts", conflicts)),
        ),
        Badge::Saved => save(t("git.only_here").to_string()),
        Badge::ToSave(count) => save(counted("git.to_save", count)),
        Badge::Pending(count) => {
            let line = with_last(counted("git.to_send", count), last, now);
            sync("git-state-pending", true, IconName::Clock, line)
        }
        Badge::Stopped => {
            let reason = stop.map(warnings::title).unwrap_or_default();
            let line = with_last(format!("{reason}."), last, now);
            sync("git-state-stopped", true, IconName::CloudOff, line)
        }
        Badge::UpToDate | Badge::Syncing => {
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
    use crate::{ChangeKind, Changed, Conflict, GitError, Side, Status, Step, Stop};

    fn status(remote: bool, unsent: &[&str], paths: &[&str]) -> Status {
        let unsent = unsent.iter().map(|path| VaultPath::new(path).unwrap());
        let changes = paths.iter().map(|path| Changed {
            path: VaultPath::new(path).unwrap(),
            kind: ChangeKind::Edited,
        });
        Status {
            remote: remote.then(|| "git@exemplo.org:notas.git".to_owned()),
            unsent: unsent.collect(),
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
        let four = status(true, &["b.md", "d.md"], &["a.md", "b.md", "c.md"]);
        let clean = status(true, &[], &[]);
        assert_eq!(
            said(&four, None, Some(&last)),
            texts(
                "Sincronizar agora",
                "4 mudanças para enviar. Última vez hoje, 14:02."
            )
        );
        assert_eq!(
            said(&clean, None, None),
            texts("Sincronizar agora", "Tudo enviado.")
        );
        assert_eq!(
            said(&status(false, &[], &[]), None, None),
            texts("Guardar agora", "Guardado só neste computador.")
        );
        assert_eq!(
            said(&clean, Some(Step::Receiving { saved: 4 }), None),
            texts(
                "Recebendo…",
                "Guardou 4 mudanças. Agora recebendo as de lá."
            )
        );
    }

    #[test]
    fn the_bar_counts_what_is_left() {
        i18n::add(crate::PLUGIN.locales);
        i18n::set_language(Lang::PtBr);
        let conflicts = Stop::Conflicts(Vec::new());
        let of = |status: &Status| badge(status, None, Some(&conflicts)).text();
        assert_eq!(of(&status(true, &[], &[])), "Em dia");
        assert_eq!(of(&status(true, &["a.md", "b.md"], &[])), "2 para enviar");
        assert_eq!(Badge::Conflicts(1).text(), "1 arquivo em conflito");
        assert_eq!(Badge::Syncing.text(), "Sincronizando…");
    }

    #[test]
    fn without_an_address_nothing_is_left_to_send() {
        i18n::add(crate::PLUGIN.locales);
        i18n::set_language(Lang::PtBr);
        let of = |status: &Status| badge(status, None, None).text();
        assert_eq!(of(&status(false, &[], &["a.md"])), "1 para guardar");
        assert_eq!(of(&status(false, &[], &[])), "Guardado aqui");
    }

    #[test]
    fn a_stopped_sync_is_not_up_to_date() {
        i18n::add(crate::PLUGIN.locales);
        i18n::set_language(Lang::PtBr);
        let (clean, last) = (status(true, &[], &[]), now());
        let line = |stop: &Stop| summary(&clean, None, Some(stop), Some(&last), &now()).line;
        for (stop, said) in [
            (
                Stop::Error(GitError::Denied(String::new())),
                "O repositório recusou o acesso. Última vez hoje, 15:00.",
            ),
            (
                Stop::OtherHistory,
                "O repositório tem outro histórico. Última vez hoje, 15:00.",
            ),
            (
                Stop::Error(GitError::Cancelled),
                "Não foi possível sincronizar. Última vez hoje, 15:00.",
            ),
        ] {
            assert_eq!(badge(&clean, None, Some(&stop)), Badge::Stopped);
            assert_eq!(line(&stop), said);
        }
        // Com algo por enviar, é isso que se diz.
        let left = status(true, &[], &["a.md"]);
        let stop = Stop::Error(GitError::Offline);
        assert_eq!(badge(&left, None, Some(&stop)), Badge::Pending(1));
        let conflicts = Stop::Conflicts(vec![Conflict {
            path: VaultPath::new("a.md").unwrap(),
            ours: Side::Deleted,
            theirs: Side::Text(String::new()),
        }]);
        assert_eq!(line(&conflicts), "1 arquivo em conflito.");
    }

    #[test]
    fn hidden_folders_share_one_row() {
        let changed = status(
            true,
            &[],
            &[".scriba/config.json", ".scriba/types.json", "a.md"],
        );
        let rows = rows(&changed);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows.last(), Some(&Row::Settings));
    }
}
