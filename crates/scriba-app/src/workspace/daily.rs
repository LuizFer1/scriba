//! Notas diárias e modelos. A pasta, o formato do nome e o modelo são do vault
//! ([`super::store::VaultConfig`]).

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use std::time::Duration;

use jiff::civil::DateTime;
use scriba_core::vault::VaultPath;

use super::Workspace;
use super::note_view::NoteMode;
use crate::i18n::{t, tf};

const DATE: &str = "YYYY-MM-DD";

/// Troca `YYYY`, `YY`, `MM`, `DD`, `HH`, `mm` e `ss` por `when`; o resto fica
/// como está.
pub(crate) fn format_date(format: &str, when: DateTime) -> String {
    let tokens: [(&str, String); 7] = [
        ("YYYY", format!("{:04}", when.year())),
        ("YY", format!("{:02}", when.year().rem_euclid(100))),
        ("MM", format!("{:02}", when.month())),
        ("DD", format!("{:02}", when.day())),
        ("HH", format!("{:02}", when.hour())),
        ("mm", format!("{:02}", when.minute())),
        ("ss", format!("{:02}", when.second())),
    ];
    let mut out = String::new();
    let mut rest = format;
    while let Some(next) = rest.chars().next() {
        match tokens.iter().find(|(token, _)| rest.starts_with(token)) {
            Some((token, value)) => {
                out.push_str(value);
                rest = &rest[token.len()..];
            }
            None => {
                out.push(next);
                rest = &rest[next.len_utf8()..];
            }
        }
    }
    out
}

/// Preenche `{{date}}`, `{{time}}`, `{{title}}`, `{{date:FORMATO}}` e
/// `{{time:FORMATO}}` (sem formato valem `date_format` e `time_format`); outras
/// chaves ficam como estão. Devolve também a posição do primeiro `{{cursor}}`,
/// que some; os seguintes ficam como chaves desconhecidas.
pub(crate) fn expand(
    template: &str,
    title: &str,
    when: DateTime,
    (date_format, time_format): (&str, &str),
) -> (String, Option<usize>) {
    let mut out = String::new();
    let mut cursor = None;
    let mut rest = template;
    while let Some(open) = rest.find("{{") {
        out.push_str(&rest[..open]);
        let after = &rest[open + 2..];
        let Some(close) = after.find("}}") else {
            rest = &rest[open..];
            break;
        };
        let inside = &after[..close];
        let (name, format) = match inside.split_once(':') {
            Some((name, format)) => (name.trim(), Some(format.trim())),
            None => (inside.trim(), None),
        };
        match name {
            "date" => out.push_str(&format_date(format.unwrap_or(date_format), when)),
            "time" => out.push_str(&format_date(format.unwrap_or(time_format), when)),
            "title" => out.push_str(title),
            "cursor" if cursor.is_none() => cursor = Some(out.len()),
            _ => out.push_str(&rest[open..open + close + 4]),
        }
        rest = &after[close + 2..];
    }
    out.push_str(rest);
    (out, cursor)
}

/// Onde fica a nota diária de `when`.
pub(crate) fn daily_path(folder: &str, format: &str, when: DateTime) -> Option<VaultPath> {
    let format = if format.trim().is_empty() {
        DATE
    } else {
        format.trim()
    };
    let name = format_date(format, when);
    let folder = folder.trim().trim_matches(['/', '\\']);
    let path = if folder.is_empty() {
        format!("{name}.md")
    } else {
        format!("{folder}/{name}.md")
    };
    VaultPath::new(&path).ok()
}

pub(crate) fn now() -> DateTime {
    jiff::Zoned::now().datetime()
}

impl Workspace {
    /// Abre a nota de hoje, criando-a do modelo se ainda não existe.
    pub fn open_daily_note(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((path, cursor)) = self.ensure_daily_note(window, cx) else {
            return;
        };
        self.open_note(&path, false, window, cx);
        if let Some(at) = cursor {
            self.reveal_in_active(at..at, window, cx);
        }
    }

    /// Garante a nota de hoje, criando-a do modelo se falta. Devolve o caminho e
    /// o cursor do modelo (só quando criou), ou `None` se não deu.
    pub(crate) fn ensure_daily_note(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(VaultPath, Option<usize>)> {
        let Some(fs) = self.fs(cx) else {
            self.pick_vault(window, cx);
            return None;
        };
        let config = self.store.read(cx).config().clone();
        let when = now();
        let formats = (config.date_format.as_str(), config.time_format.as_str());
        let Some(path) = daily_path(&config.daily_folder, &config.daily_format, when) else {
            let message = tf("daily.bad_format", &[("format", &config.daily_format)]);
            self.toast_error(message, window, cx);
            return None;
        };
        if fs.read(&path).is_ok() {
            return Some((path, None));
        }
        let template = config.daily_template.trim();
        let (content, cursor) = if template.is_empty() {
            (String::new(), None)
        } else {
            let name = if template.to_lowercase().ends_with(".md") {
                template.to_owned()
            } else {
                format!("{template}.md")
            };
            match VaultPath::new(&name).ok().and_then(|p| fs.read(&p).ok()) {
                Some(note) => expand(&note.content, path.stem(), when, formats),
                None => {
                    let message = tf("daily.missing_template", &[("name", &name)]);
                    window.push_notification(Notification::warning(message), cx);
                    (String::new(), None)
                }
            }
        };
        let created = self.create_with(&path, &content, window, cx);
        created.then_some((path, cursor))
    }

    /// Os modelos disponíveis: as notas da pasta configurada.
    pub(crate) fn templates(&self, cx: &App) -> Vec<VaultPath> {
        let folder = self.store.read(cx).config().templates_folder.clone();
        let folder = folder.trim().trim_matches(['/', '\\']).to_lowercase();
        let inside = format!("{folder}/");
        self.vault
            .read(cx)
            .notes()
            .into_iter()
            .filter(|note| !folder.is_empty() && note.as_str().to_lowercase().starts_with(&inside))
            .collect()
    }

    /// Insere o modelo no cursor da nota em foco.
    pub fn insert_template(
        &mut self,
        template: &VaultPath,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(fs) = self.fs(cx) else { return };
        let Some((view, title)) = self
            .active_note()
            .map(|note| (note.view.clone(), note.path.stem().to_owned()))
        else {
            return;
        };
        if view.read(cx).mode() == NoteMode::Reading {
            window.push_notification(Notification::info(t("template.reading")), cx);
            return;
        }
        let config = self.store.read(cx).config().clone();
        let formats = (config.date_format.as_str(), config.time_format.as_str());
        match fs.read(template) {
            Ok(note) => {
                let template = note.content.replace("\r\n", "\n");
                let (mut text, mut cursor) = expand(&template, &title, now(), formats);
                // Os fins de linha da nota que recebe; a posição vale no texto final.
                if view.read(cx).text(cx).contains("\r\n") {
                    let lines = |end: usize| text[..end].matches('\n').count();
                    cursor = cursor.map(|at| at + lines(at));
                    text = text.replace('\n', "\r\n");
                }
                let editor = view.read(cx).editor().clone();
                let start = editor.read(cx).selection().start;
                view.update(cx, |view, cx| view.insert(&text, window, cx));
                match cursor {
                    Some(at) => self.reveal_in_active(start + at..start + at, window, cx),
                    None => self.focus_active(window, cx),
                }
            }
            Err(error) => self.report(error, window, cx),
        }
    }
}

/// Quanto falta para o dia virar, com um segundo de folga.
pub(crate) fn until_tomorrow(now: &jiff::Zoned) -> Duration {
    let tomorrow = now
        .date()
        .tomorrow()
        .and_then(|date| date.to_zoned(now.time_zone().clone()));
    match tomorrow {
        Ok(tomorrow) => now.duration_until(&tomorrow).unsigned_abs() + Duration::from_secs(1),
        Err(_) => Duration::from_secs(3600),
    }
}

#[cfg(test)]
mod tests {
    // Importação explícita: `use super::*` traria o `test` do GPUI.
    use jiff::civil::datetime;

    use super::{daily_path, expand, format_date, until_tomorrow};

    const FORMATS: (&str, &str) = ("YYYY-MM-DD", "HH:mm");

    #[test]
    fn date_formats_replace_known_tokens_only() {
        let when = datetime(2026, 3, 7, 9, 5, 2, 0);
        assert_eq!(
            format_date("YYYY-MM-DD HH:mm:ss", when),
            "2026-03-07 09:05:02"
        );
        assert_eq!(format_date("DD.MM.YY ção %Q", when), "07.03.26 ção %Q");
        assert_eq!(format_date("", when), "");
    }

    #[test]
    fn templates_fill_the_variables() {
        let when = datetime(2026, 3, 7, 9, 5, 0, 0);
        let template = "# {{title}}\n{{date}} {{ time }} {{date:DD/MM}} {{x}} {{";
        assert_eq!(
            expand(template, "Dia", when, FORMATS),
            ("# Dia\n2026-03-07 09:05 07/03 {{x}} {{".into(), None)
        );
    }

    #[test]
    fn the_cursor_variable_marks_the_spot_and_disappears() {
        let when = datetime(2026, 3, 7, 9, 5, 0, 0);
        assert_eq!(
            expand("ab{{cursor}}cd{{cursor}}", "T", when, FORMATS),
            ("abcd{{cursor}}".into(), Some(2))
        );
    }

    #[test]
    fn date_and_time_without_format_use_the_vault_formats() {
        let when = datetime(2026, 3, 7, 9, 5, 0, 0);
        let (text, _) = expand("{{date}} {{time}} {{date:YY}}", "T", when, ("DD/MM", "HH"));
        assert_eq!(text, "07/03 09 26");
    }

    #[test]
    fn the_daily_note_path_follows_folder_and_format() {
        let when = datetime(2026, 3, 7, 0, 0, 0, 0);
        let path = |folder, format| daily_path(folder, format, when).map(|p| p.to_string());
        assert_eq!(path("", ""), Some("2026-03-07.md".into()));
        assert_eq!(
            path("/Diário/", "YYYY/MM/DD"),
            Some("Diário/2026/03/07.md".into())
        );
        assert_eq!(path("..", "YYYY"), None);
    }

    #[test]
    fn the_day_turns_a_second_after_midnight() {
        let when = datetime(2026, 3, 7, 23, 59, 30, 0).in_tz("UTC").unwrap();
        assert_eq!(until_tomorrow(&when).as_secs(), 31);
    }
}
