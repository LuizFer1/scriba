//! Os comandos da janela principal e seus atalhos.

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::*;

use super::Handler;
use crate::app;
use crate::commands::Command;
use crate::editor::{Format, MarkdownEditor};
use crate::i18n::{t, tf};
use crate::settings::ThemeChoice;
use crate::theme::tokens;
use crate::update;
use crate::workspace::note_view::NoteMode;
use crate::workspace::palette::WorkspaceAction;
use crate::workspace::{ExportFormat, Workspace};

pub(super) fn command(
    id: &'static str,
    title_key: &'static str,
    default_keys: &'static [&'static str],
    run: Handler,
) -> Command<Handler> {
    Command {
        id,
        title_key,
        default_keys,
        run,
    }
}

pub(super) fn all() -> Vec<Command<Handler>> {
    vec![
        command("note.new", "cmd.note_new", &["ctrl-n"], |w, window, cx| {
            w.prompt_new_note(None, window, cx)
        }),
        command("base.new", "cmd.base_new", &[], |w, window, cx| {
            w.new_base(window, cx)
        }),
        command("folder.new", "cmd.folder_new", &[], |w, window, cx| {
            w.prompt_new_folder(None, window, cx)
        }),
        command(
            "vault.open",
            "cmd.vault_open",
            &["ctrl-shift-o"],
            |w, window, cx| w.pick_vault(window, cx),
        ),
        command("vault.close", "cmd.vault_close", &[], |w, window, cx| {
            w.close_vault(window, cx)
        }),
        command("vault.back", "cmd.vault_back", &[], |w, window, cx| {
            w.back_to_vault(window, cx)
        }),
        command(
            "workspace.save",
            "cmd.workspace_save",
            &[],
            |w, window, cx| w.prompt_save_workspace(window, cx),
        ),
        command(
            "workspace.load",
            "cmd.workspace_load",
            &[],
            |w, window, cx| w.open_workspaces(WorkspaceAction::Load, window, cx),
        ),
        command(
            "workspace.delete",
            "cmd.workspace_delete",
            &[],
            |w, window, cx| w.open_workspaces(WorkspaceAction::Delete, window, cx),
        ),
        command(
            "note.quick_open",
            "cmd.quick_open",
            &["ctrl-o"],
            |w, window, cx| w.open_quick_open(window, cx),
        ),
        command(
            "tab.close",
            "cmd.tab_close",
            &["ctrl-w"],
            |w, window, cx| w.close_active_tab(window, cx),
        ),
        command(
            "nav.back",
            "cmd.nav_back",
            &["alt-left"],
            |w, window, cx| w.nav_back(window, cx),
        ),
        command(
            "nav.forward",
            "cmd.nav_forward",
            &["alt-right"],
            |w, window, cx| w.nav_forward(window, cx),
        ),
        command(
            "tab.next",
            "cmd.tab_next",
            &["ctrl-tab"],
            |w, window, cx| w.cycle_tabs(true, window, cx),
        ),
        command(
            "tab.previous",
            "cmd.tab_previous",
            &["ctrl-shift-tab"],
            |w, window, cx| w.cycle_tabs(false, window, cx),
        ),
        command("tab.pin", "cmd.tab_pin", &[], |w, window, cx| {
            w.toggle_pin_active(window, cx)
        }),
        command(
            "tab.close_others",
            "cmd.tab_close_others",
            &[],
            |w, window, cx| w.close_others_of_active(window, cx),
        ),
        command(
            "tab.close_right",
            "cmd.tab_close_right",
            &[],
            |w, window, cx| w.close_right_of_active(window, cx),
        ),
        command(
            "tab.split",
            "cmd.tab_split",
            &["ctrl-shift-enter"],
            |w, window, cx| w.split_right(window, cx),
        ),
        command(
            "file.save",
            "cmd.file_save",
            &["ctrl-s"],
            |w, window, cx| w.save_active(window, cx),
        ),
        command(
            "view.toggle_sidebar",
            "cmd.toggle_sidebar",
            &["ctrl-\\"],
            |w, _, cx| w.toggle_sidebar(cx),
        ),
        command(
            "view.toggle_right_sidebar",
            "cmd.toggle_right_sidebar",
            &["ctrl-shift-\\"],
            |w, _, cx| w.toggle_right_sidebar(cx),
        ),
        command("view.theme_toggle", "cmd.theme_toggle", &[], |_, _, cx| {
            use gpui_kit::component::ActiveTheme as _;
            let choice = if cx.theme().mode.is_dark() {
                ThemeChoice::Light
            } else {
                ThemeChoice::Dark
            };
            set_theme(choice, cx);
        }),
        command(
            "settings.open_folder",
            "cmd.settings_open_folder",
            &[],
            |_, _, cx| app::open_config_folder(cx),
        ),
        command(
            "theme.create_example",
            "cmd.theme_create_example",
            &[],
            |_, window, cx| create_theme_example(window, cx),
        ),
        command("view.theme_light", "cmd.theme_light", &[], |_, _, cx| {
            set_theme(ThemeChoice::Light, cx)
        }),
        command("view.theme_dark", "cmd.theme_dark", &[], |_, _, cx| {
            set_theme(ThemeChoice::Dark, cx)
        }),
        command("view.theme_system", "cmd.theme_system", &[], |_, _, cx| {
            set_theme(ThemeChoice::System, cx)
        }),
        command("view.zoom_in", "cmd.zoom_in", &["ctrl-="], |_, _, cx| {
            zoom_by(0.1, cx)
        }),
        command("view.zoom_out", "cmd.zoom_out", &["ctrl--"], |_, _, cx| {
            zoom_by(-0.1, cx)
        }),
        command(
            "view.zoom_reset",
            "cmd.zoom_reset",
            &["ctrl-0"],
            |_, _, cx| {
                app::update_settings(cx, |settings| settings.appearance.zoom = 1.0);
            },
        ),
        command(
            "editor.mode_cycle",
            "cmd.mode_cycle",
            &["ctrl-shift-e"],
            |w, window, cx| w.cycle_mode(window, cx),
        ),
        command("editor.mode_live", "cmd.mode_live", &[], |w, window, cx| {
            w.set_mode(NoteMode::Live, window, cx)
        }),
        command(
            "editor.mode_source",
            "cmd.mode_source",
            &[],
            |w, window, cx| w.set_mode(NoteMode::Source, window, cx),
        ),
        command(
            "editor.mode_reading",
            "cmd.mode_reading",
            &[],
            |w, window, cx| w.set_mode(NoteMode::Reading, window, cx),
        ),
        command(
            "base.toggle_source",
            "cmd.base_toggle_source",
            &[],
            |w, window, cx| w.toggle_base_source(window, cx),
        ),
        command(
            "base.focus_table",
            "cmd.base_focus_table",
            &[],
            |w, window, cx| w.focus_active(window, cx),
        ),
        command(
            "query.focus_results",
            "cmd.query_focus_results",
            &[],
            |w, _, cx| w.focus_query_results(cx),
        ),
        command(
            "palette.open",
            "cmd.palette",
            &["ctrl-p", "ctrl-shift-p"],
            |w, window, cx| w.open_palette(window, cx),
        ),
        command(
            "settings.open",
            "cmd.settings",
            &["ctrl-,"],
            |w, window, cx| w.open_view("settings", window, cx),
        ),
        command(
            "note.rename",
            "cmd.note_rename",
            &["f2"],
            |w, window, cx| w.rename_active(window, cx),
        ),
        command("note.delete", "cmd.note_delete", &[], |w, window, cx| {
            w.delete_active(window, cx)
        }),
        command("note.reveal", "cmd.note_reveal", &[], |w, _, cx| {
            w.reveal_active(cx)
        }),
        command("note.move", "cmd.note_move", &[], |w, window, cx| {
            w.open_move_note(window, cx)
        }),
        command(
            "note.copy_path",
            "cmd.note_copy_path",
            &[],
            |w, window, cx| w.copy_active_path(window, cx),
        ),
        command(
            "note.export_html",
            "cmd.note_export_html",
            &[],
            |w, window, cx| w.open_export_dialog(ExportFormat::Html, window, cx),
        ),
        command(
            "note.export_pdf",
            "cmd.note_export_pdf",
            &[],
            |w, window, cx| w.open_export_dialog(ExportFormat::Pdf, window, cx),
        ),
        command("note.extract", "cmd.note_extract", &[], |w, window, cx| {
            w.extract_selection(window, cx)
        }),
        command("note.merge", "cmd.note_merge", &[], |w, window, cx| {
            w.open_merge(window, cx)
        }),
        command(
            "view.search",
            "cmd.search",
            &["ctrl-shift-f"],
            |w, window, cx| w.open_search(window, cx),
        ),
        command("view.tags", "cmd.tags", &[], |w, window, cx| {
            w.open_view("tags", window, cx)
        }),
        command("view.backlinks", "cmd.backlinks", &[], |w, window, cx| {
            w.open_view("backlinks", window, cx)
        }),
        command("view.outgoing", "cmd.outgoing", &[], |w, window, cx| {
            w.open_view("outgoing", window, cx)
        }),
        command("view.outline", "cmd.outline", &[], |w, window, cx| {
            w.open_view("outline", window, cx)
        }),
        command(
            "note.daily",
            "cmd.daily",
            &["ctrl-shift-d"],
            |w, window, cx| w.open_daily_note(window, cx),
        ),
        command(
            "template.insert",
            "cmd.template_insert",
            &[],
            |w, window, cx| w.open_templates(window, cx),
        ),
        command("note.favorite", "cmd.favorite", &[], |w, _, cx| {
            w.toggle_active_favorite(cx)
        }),
        command("update.check", "cmd.update_check", &[], |w, window, cx| {
            w.check_for_updates(window, cx)
        }),
        // Sem versão baixada ainda, procura uma.
        command(
            "update.restart",
            "cmd.update_restart",
            &[],
            |w, window, cx| match update::status(cx) {
                update::Status::Ready(_) => w.restart_to_update(window, cx),
                _ => w.check_for_updates(window, cx),
            },
        ),
        command("app.quit", "cmd.quit", &["ctrl-q"], |w, window, cx| {
            w.quit(window, cx)
        }),
        command(
            "format.bold",
            "cmd.format_bold",
            &["ctrl-b"],
            |w, window, cx| w.format(Format::Bold, window, cx),
        ),
        command(
            "format.italic",
            "cmd.format_italic",
            &["ctrl-i"],
            |w, window, cx| w.format(Format::Italic, window, cx),
        ),
        command(
            "format.strikethrough",
            "cmd.format_strikethrough",
            &["ctrl-shift-x"],
            |w, window, cx| w.format(Format::Strikethrough, window, cx),
        ),
        command(
            "format.highlight",
            "cmd.format_highlight",
            &[],
            |w, window, cx| w.format(Format::Highlight, window, cx),
        ),
        command(
            "format.comment",
            "cmd.format_comment",
            &[],
            |w, window, cx| w.format(Format::Comment, window, cx),
        ),
        command(
            "format.code",
            "cmd.format_code",
            &["ctrl-e"],
            |w, window, cx| w.format(Format::Code, window, cx),
        ),
        command(
            "format.link",
            "cmd.format_link",
            &["ctrl-k"],
            |w, window, cx| w.format(Format::Link, window, cx),
        ),
        command(
            "format.heading1",
            "cmd.format_heading1",
            &["ctrl-shift-1"],
            |w, window, cx| w.format(Format::Heading(1), window, cx),
        ),
        command(
            "format.heading2",
            "cmd.format_heading2",
            &["ctrl-shift-2"],
            |w, window, cx| w.format(Format::Heading(2), window, cx),
        ),
        command(
            "format.heading3",
            "cmd.format_heading3",
            &["ctrl-shift-3"],
            |w, window, cx| w.format(Format::Heading(3), window, cx),
        ),
        command(
            "format.heading4",
            "cmd.format_heading4",
            &["ctrl-shift-4"],
            |w, window, cx| w.format(Format::Heading(4), window, cx),
        ),
        command(
            "format.heading5",
            "cmd.format_heading5",
            &["ctrl-shift-5"],
            |w, window, cx| w.format(Format::Heading(5), window, cx),
        ),
        command(
            "format.heading6",
            "cmd.format_heading6",
            &["ctrl-shift-6"],
            |w, window, cx| w.format(Format::Heading(6), window, cx),
        ),
        command(
            "editor.paste_plain",
            "cmd.paste_plain",
            &["ctrl-shift-v"],
            |w, window, cx| {
                if let Some(editor) = w.active_editor(cx) {
                    editor.update(cx, |editor, cx| editor.paste_plain(window, cx));
                }
            },
        ),
        command(
            "editor.move_item_up",
            "cmd.move_item_up",
            &["alt-up"],
            |w, _, cx| w.edit_active(|e, cx| e.move_item(true, cx), cx),
        ),
        command(
            "editor.move_item_down",
            "cmd.move_item_down",
            &["alt-down"],
            |w, _, cx| w.edit_active(|e, cx| e.move_item(false, cx), cx),
        ),
        command(
            "editor.copy_code_block",
            "cmd.copy_code_block",
            &[],
            |w, _, cx| w.edit_active(MarkdownEditor::copy_code_block, cx),
        ),
        command("editor.find", "cmd.find", &["ctrl-f"], |w, window, cx| {
            w.open_find(false, window, cx)
        }),
        command(
            "editor.replace",
            "cmd.replace",
            &["ctrl-h"],
            |w, window, cx| w.open_find(true, window, cx),
        ),
        command(
            "editor.fold_all",
            "cmd.fold_all",
            &["ctrl-shift-["],
            |w, _, cx| w.edit_active(MarkdownEditor::fold_all, cx),
        ),
        command(
            "editor.unfold_all",
            "cmd.unfold_all",
            &["ctrl-shift-]"],
            |w, _, cx| w.edit_active(MarkdownEditor::unfold_all, cx),
        ),
        command(
            "properties.add",
            "cmd.properties_add",
            &["ctrl-;"],
            |w, window, cx| w.add_properties(window, cx),
        ),
        command("editor.fold_toggle", "cmd.fold_toggle", &[], |w, _, cx| {
            w.edit_active(MarkdownEditor::toggle_fold_at_cursor, cx)
        }),
        command(
            "format.heading_none",
            "cmd.format_heading_none",
            &["ctrl-shift-0"],
            |w, window, cx| w.format(Format::Heading(0), window, cx),
        ),
        command(
            "format.bullet_list",
            "cmd.format_bullet_list",
            &[],
            |w, window, cx| w.format(Format::BulletList, window, cx),
        ),
        command(
            "format.numbered_list",
            "cmd.format_numbered_list",
            &[],
            |w, window, cx| w.format(Format::NumberedList, window, cx),
        ),
        command(
            "format.task_list",
            "cmd.format_task_list",
            &[],
            |w, window, cx| w.format(Format::TaskList, window, cx),
        ),
        command("format.quote", "cmd.format_quote", &[], |w, window, cx| {
            w.format(Format::Quote, window, cx)
        }),
        command(
            "format.code_block",
            "cmd.format_code_block",
            &[],
            |w, window, cx| w.format(Format::CodeBlock, window, cx),
        ),
    ]
}

/// Grava o `theme.json` de exemplo se não existir e abre a pasta.
fn create_theme_example(window: &mut Window, cx: &mut App) {
    let Some(folder) = app::config_folder(cx) else {
        return;
    };
    match tokens::write_example(&folder) {
        Ok(true) => {}
        Ok(false) => {
            window.push_notification(Notification::new().message(t("theme.example.exists")), cx)
        }
        Err(error) => {
            window.push_notification(
                Notification::error(tf("theme.example.failed", &[("error", &error.to_string())])),
                cx,
            );
            return;
        }
    }
    cx.reveal_path(&folder.join(tokens::FILE_NAME));
}

fn set_theme(choice: ThemeChoice, cx: &mut Context<Workspace>) {
    app::update_settings(cx, |settings| settings.appearance.theme = choice);
}

fn zoom_by(step: f32, cx: &mut Context<Workspace>) {
    app::update_settings(cx, |settings| settings.appearance.zoom += step);
}
