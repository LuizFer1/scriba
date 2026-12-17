//! Datas e nota diária: formatos de data, modelos e o plano da nota de hoje.

use jiff::civil::DateTime;

use crate::vault::{VaultConfig, VaultPath};

const DATE: &str = "YYYY-MM-DD";

/// Troca `YYYY`, `YY`, `MM`, `DD`, `HH`, `mm` e `ss` por `when`; o resto fica
/// como está.
pub fn format_date(format: &str, when: DateTime) -> String {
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
pub fn expand(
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
pub fn daily_path(folder: &str, format: &str, when: DateTime) -> Option<VaultPath> {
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

/// O que criar para a nota diária de um dia.
#[derive(Debug, PartialEq, Eq)]
pub struct DailyPlan {
    pub path: VaultPath,
    pub content: String,
    /// Posição do `{{cursor}}` do modelo em `content`.
    pub cursor: Option<usize>,
    /// Nome do modelo configurado que `read_template` não achou.
    pub missing_template: Option<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum DailyError {
    /// O formato (ou a pasta) não dá um caminho válido no vault.
    BadFormat(String),
}

/// Planeja a nota diária de `when`: o caminho e o texto, vindo do modelo
/// configurado (lido por `read_template`) ou em branco. Não toca o disco.
pub fn daily_note(
    config: &VaultConfig,
    when: DateTime,
    read_template: impl Fn(&VaultPath) -> Option<String>,
) -> Result<DailyPlan, DailyError> {
    let path = daily_path(&config.daily_folder, &config.daily_format, when)
        .ok_or_else(|| DailyError::BadFormat(config.daily_format.clone()))?;
    let mut plan = DailyPlan {
        path,
        content: String::new(),
        cursor: None,
        missing_template: None,
    };
    let template = config.daily_template.trim();
    if template.is_empty() {
        return Ok(plan);
    }
    let name = if template.to_lowercase().ends_with(".md") {
        template.to_owned()
    } else {
        format!("{template}.md")
    };
    let formats = (config.date_format.as_str(), config.time_format.as_str());
    match VaultPath::new(&name).ok().and_then(|p| read_template(&p)) {
        Some(text) => (plan.content, plan.cursor) = expand(&text, plan.path.stem(), when, formats),
        None => plan.missing_template = Some(name),
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use jiff::civil::datetime;

    use super::*;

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

    fn config(folder: &str, format: &str, template: &str) -> VaultConfig {
        VaultConfig {
            daily_folder: folder.into(),
            daily_format: format.into(),
            daily_template: template.into(),
            ..VaultConfig::default()
        }
    }

    fn plan(config: &VaultConfig, template: Option<&str>) -> Result<DailyPlan, DailyError> {
        let when = datetime(2026, 3, 7, 9, 5, 0, 0);
        daily_note(config, when, |_| template.map(str::to_owned))
    }

    #[test]
    fn a_daily_note_without_template_is_empty() {
        let plan = plan(&config("", "", ""), Some("ignored")).unwrap();
        assert_eq!(plan.path.as_str(), "2026-03-07.md");
        assert_eq!((plan.content.as_str(), plan.cursor), ("", None));
        assert_eq!(plan.missing_template, None);
    }

    #[test]
    fn a_missing_template_is_reported_and_the_note_is_empty() {
        let plan = plan(&config("", "", "X"), None).unwrap();
        assert_eq!(plan.missing_template.as_deref(), Some("X.md"));
        assert_eq!(plan.content, "");
    }

    #[test]
    fn the_template_is_expanded_with_the_note_title() {
        let plan = plan(&config("", "", "T.MD"), Some("# {{title}}{{cursor}}")).unwrap();
        assert_eq!(
            (plan.content.as_str(), plan.cursor),
            ("# 2026-03-07", Some(12))
        );
    }

    #[test]
    fn the_folder_may_come_with_slashes() {
        let plan = plan(&config("/Diário/", "YYYY/MM/DD", ""), None).unwrap();
        assert_eq!(plan.path.as_str(), "Diário/2026/03/07.md");
    }

    #[test]
    fn a_bad_format_is_an_error() {
        let bad = plan(&config("..", "YYYY", ""), None);
        assert_eq!(bad, Err(DailyError::BadFormat("YYYY".into())));
    }
}
