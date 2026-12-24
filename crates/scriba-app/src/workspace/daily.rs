//! Notas diárias e modelos. A pasta, o formato do nome e o modelo são do vault
//! ([`super::store::VaultConfig`]).

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use std::time::Duration;

use jiff::civil::{Date, DateTime, Time};
use scriba_core::vault::VaultPath;
use scriba_features::time::{DailyError, daily_note, daily_path, expand};

use super::Workspace;
use super::note_view::NoteMode;
use crate::i18n::{t, tf};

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

    /// A nota diária de `date`, quando ela já existe.
    pub(crate) fn daily_note_on(&self, date: Date, cx: &App) -> Option<VaultPath> {
        let fs = self.fs(cx)?;
        let config = self.store.read(cx).config();
        let when = date.to_datetime(Time::midnight());
        let path = daily_path(&config.daily_folder, &config.daily_format, when)?;
        fs.modified(&path).is_some().then_some(path)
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
        if self.vault.read(cx).mode.is_standalone() {
            self.toast_error(t("daily.standalone"), window, cx);
            return None;
        }
        let config = self.store.read(cx).config().clone();
        let read = |path: &VaultPath| fs.read(path).ok().map(|note| note.content);
        let plan = match daily_note(&config, now(), read) {
            Ok(plan) => plan,
            Err(DailyError::BadFormat(format)) => {
                self.toast_error(tf("daily.bad_format", &[("format", &format)]), window, cx);
                return None;
            }
        };
        if fs.read(&plan.path).is_ok() {
            return Some((plan.path, None));
        }
        if let Some(name) = &plan.missing_template {
            let message = tf("daily.missing_template", &[("name", name)]);
            window.push_notification(Notification::warning(message), cx);
        }
        let created = self.create_with(&plan.path, &plan.content, window, cx);
        created.then_some((plan.path, plan.cursor))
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

    use super::until_tomorrow;

    #[test]
    fn the_day_turns_a_second_after_midnight() {
        let when = datetime(2026, 3, 7, 23, 59, 30, 0).in_tz("UTC").unwrap();
        assert_eq!(until_tomorrow(&when).as_secs(), 31);
    }
}
