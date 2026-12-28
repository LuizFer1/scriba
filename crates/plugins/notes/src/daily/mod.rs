//! Notas diárias e modelos. A pasta, o formato do nome e o modelo são do vault
//! ([`scriba_shell::workspace::store::VaultConfig`]).

mod settings;

use gpui_kit::assets::IconName;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;
use scriba_core::vault::VaultPath;
use scriba_features::time::{DailyError, daily_note, expand};

use scriba_shell::commands::Command;
use scriba_shell::commands::shell::register_command_after;
use scriba_shell::i18n::{t, tf};
use scriba_shell::plugins::{self, About, Brings, Plugin, Profile, Registrar, With};
use scriba_shell::settings_page::registry::{Group, SettingsPage, register_settings_page};
use scriba_shell::settings_page::vault_field::{folder_prefix, is_inside};
use scriba_shell::workspace::clock::now;
use scriba_shell::workspace::external::register_default_note;
use scriba_shell::workspace::note_view::NoteMode;
use scriba_shell::workspace::{FilePick, Workspace};

pub const PLUGIN: Plugin = Plugin {
    id: "daily",
    profile: Profile::Notes,
    locales: crate::LOCALES,
    register,
    about: Some(About {
        icon: IconName::NotebookText,
        group: plugins::Group::Notes,
        order: 5,
        brings: &[
            Brings {
                icon: IconName::Terminal,
                key: "plugin.daily.today",
                command: Some("note.daily"),
            },
            Brings {
                icon: IconName::Terminal,
                key: "plugin.daily.insert",
                command: Some("template.insert"),
            },
            Brings {
                icon: IconName::Settings,
                key: "plugin.daily.page",
                command: None,
            },
        ],
        with: &[
            With {
                id: "tasks",
                key: "plugin.daily.with.tasks",
            },
            With {
                id: "calendar",
                key: "plugin.daily.with.calendar",
            },
            With {
                id: "agents",
                key: "plugin.daily.with.agents",
            },
        ],
    }),
    needs: &[],
    ask: None,
    arrives_off: false,
};

/// A nota dos pedidos de fora, a página "Diárias e modelos" e os comandos.
fn register(cx: &mut Registrar) {
    register_default_note(cx, |workspace, window, cx| {
        ensure_today(workspace, window, cx).map(|(path, _)| path)
    });
    register_settings_page(
        cx,
        SettingsPage {
            group: Group::Vault,
            order: 0,
            build: settings::page,
            takes_vault_sections: true,
        },
    );
    // Depois do último painel registrado, na ordem da paleta e dos atalhos.
    register_command_after(
        cx,
        "view.outline",
        Command {
            standalone: false,
            on_empty_pane: Some(IconName::CalendarDays),
            group: Some("editor"),
            ..Command::new("note.daily", "cmd.daily", &["ctrl-shift-d"], open_today)
        },
    );
    register_command_after(
        cx,
        "note.daily",
        Command::new("template.insert", "cmd.template_insert", &[], pick_template),
    );
}

/// Abre a nota de hoje, criando-a do modelo se ainda não existe.
pub fn open_today(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    let Some((path, cursor)) = ensure_today(workspace, window, cx) else {
        return;
    };
    workspace.open_note(&path, false, window, cx);
    if let Some(at) = cursor {
        workspace.reveal_in_active(at..at, window, cx);
    }
}

/// Garante a nota de hoje, criando-a do modelo se falta. Devolve o caminho e
/// o cursor do modelo (só quando criou), ou `None` se não deu.
pub fn ensure_today(
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Option<(VaultPath, Option<usize>)> {
    let Some(fs) = workspace.fs(cx) else {
        workspace.pick_vault(window, cx);
        return None;
    };
    if workspace.vault().read(cx).mode.is_standalone() {
        workspace.toast_error(t("daily.standalone"), window, cx);
        return None;
    }
    let config = workspace.store().read(cx).config().clone();
    let read = |path: &VaultPath| fs.read(path).ok().map(|note| note.content);
    let plan = match daily_note(&config, now(), read) {
        Ok(plan) => plan,
        Err(DailyError::BadFormat(format)) => {
            workspace.toast_error(tf("daily.bad_format", &[("format", &format)]), window, cx);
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
    let created = workspace.create_with(&plan.path, &plan.content, window, cx);
    created.then_some((plan.path, plan.cursor))
}

/// Os modelos disponíveis: as notas da pasta configurada.
fn templates(workspace: &Workspace, cx: &App) -> Vec<VaultPath> {
    let folder = folder_prefix(&workspace.store().read(cx).config().templates_folder);
    let notes = workspace.vault().read(cx).notes().into_iter();
    notes
        .filter(|note| !folder.is_empty() && is_inside(note, &folder))
        .collect()
}

/// Insere o modelo no cursor da nota em foco.
pub fn insert_template(
    workspace: &mut Workspace,
    template: &VaultPath,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    let Some(fs) = workspace.fs(cx) else { return };
    // O texto por trás de um quadro ou de uma base não recebe o modelo.
    let written = workspace.active_editor(cx).is_some();
    let view = workspace.active_view().filter(|_| written);
    let Some((view, path)) = view.zip(workspace.active_path()) else {
        return;
    };
    let title = path.stem();
    if view.read(cx).mode() == NoteMode::Reading {
        window.push_notification(Notification::info(t("template.reading")), cx);
        return;
    }
    let config = workspace.store().read(cx).config().clone();
    let formats = (config.date_format.as_str(), config.time_format.as_str());
    match fs.read(template) {
        Ok(note) => {
            let template = note.content.replace("\r\n", "\n");
            let (mut text, mut cursor) = expand(&template, title, now(), formats);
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
                Some(at) => workspace.reveal_in_active(start + at..start + at, window, cx),
                None => workspace.focus_active(window, cx),
            }
        }
        Err(error) => workspace.report(error, window, cx),
    }
}

/// Escolher um modelo para inserir na nota em foco.
pub fn pick_template(workspace: &mut Workspace, window: &mut Window, cx: &mut Context<Workspace>) {
    if workspace.active_editor(cx).is_none() {
        return;
    }
    let pick = FilePick {
        files: templates(workspace, cx),
        placeholder: "template.placeholder",
        empty: "template.empty",
        run: insert_template,
    };
    workspace.pick_file(pick, window, cx);
}
