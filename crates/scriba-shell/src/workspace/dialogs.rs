//! Diálogos e as operações no vault que partem deles: criar, renomear, apagar.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::app::zoomed;
use crate::theme::metrics::*;
use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariant, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::dialog::{DialogButtonProps, DialogFooter, DialogTitle};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Icon, StyledExt as _, WindowExt as _};
use gpui_kit::*;
use scriba_core::vault::VaultPath;

use super::file_kinds::file_kinds;
use super::index::Scope;
use super::tabs::{Tab, Then};
use super::{Workspace, cause};
use crate::i18n::{t, tf};
use crate::plugins::{self, Question};

/// Recebe o nome digitado; `false` mantém o diálogo aberto.
pub(super) type Accept =
    Rc<dyn Fn(&mut Workspace, &str, &mut Window, &mut Context<Workspace>) -> bool>;

/// Uma caixa de seleção abaixo do campo: o rótulo e onde fica a escolha.
pub(super) type ExtraOption = (SharedString, Rc<Cell<bool>>);

impl Workspace {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prompt_name(
        &mut self,
        title: SharedString,
        initial: String,
        ok: SharedString,
        extra: Option<ExtraOption>,
        accept: Accept,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t("dialog.name_placeholder"))
                .default_value(initial)
        });
        let workspace = cx.weak_entity();
        let focus_once = Rc::new(Cell::new(true));
        window.open_dialog(cx, move |dialog, window, cx| {
            if focus_once.replace(false) {
                let input = input.clone();
                // O diálogo foca a si mesmo ao abrir; o campo vem depois.
                window.defer(cx, move |window, cx| {
                    input.update(cx, |input, cx| {
                        input.focus(window, cx);
                        // Digitar substitui o nome sugerido.
                        input.select_all(window, cx);
                    });
                });
            }
            let submit = {
                let (input, workspace, accept) = (input.clone(), workspace.clone(), accept.clone());
                Rc::new(move |window: &mut Window, cx: &mut App| {
                    let name = input.read(cx).value().to_string();
                    workspace
                        .update(cx, |this, cx| accept(this, &name, window, cx))
                        .unwrap_or(true)
                })
            };
            let confirm = submit.clone();
            let (field, extra) = (input.clone(), extra.clone());
            dialog
                .title(title.clone())
                .w(px(420.))
                .rounded(px(RADIUS_XL))
                .content(move |content, _, _| {
                    let content = content.child(Input::new(&field));
                    match &extra {
                        Some((label, chosen)) => content.child(
                            Checkbox::new("extra")
                                .label(label.clone())
                                .checked(chosen.get())
                                .on_click({
                                    let chosen = chosen.clone();
                                    move |checked: &bool, window, _| {
                                        chosen.set(*checked);
                                        window.refresh();
                                    }
                                }),
                        ),
                        None => content,
                    }
                })
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel")
                                .label(t("dialog.cancel"))
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(Button::new("ok").primary().label(ok.clone()).on_click(
                            move |_, window, cx| {
                                if submit(window, cx) {
                                    window.close_dialog(cx);
                                }
                            },
                        )),
                )
                .on_ok(move |_, window, cx| confirm(window, cx))
        });
    }

    /// A pasta onde algo novo é criado quando não se escolheu uma.
    pub fn current_folder(&self) -> Option<VaultPath> {
        self.active_path().and_then(|path| path.parent())
    }

    pub fn expand(&mut self, folder: &VaultPath, cx: &mut Context<Self>) {
        self.vault.update(cx, |vault, cx| {
            let mut current = Some(folder.clone());
            while let Some(path) = current {
                current = path.parent();
                vault.expanded.insert(path);
            }
            cx.notify();
        });
    }

    pub fn prompt_new_note(
        &mut self,
        folder: Option<Option<VaultPath>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(fs) = self.fs(cx) else {
            return self.pick_vault(window, cx);
        };
        let folder = folder.unwrap_or_else(|| self.current_folder());
        let initial = fs.free_name(folder.as_ref(), &t("note.untitled"), ".md");
        let accept: Accept = Rc::new(move |this, name, window, cx| {
            let Some(fs) = this.fs(cx) else { return true };
            match fs.create_note(folder.as_ref(), name) {
                Ok(path) => {
                    this.index
                        .update(cx, |index, cx| index.note_saved(&path, "", cx));
                    this.refresh_tree(cx);
                    if let Some(folder) = &folder {
                        this.expand(folder, cx);
                    }
                    // Depois que o diálogo fechar, para o foco ficar na nota.
                    cx.defer_in(window, move |this, window, cx| {
                        this.open_note(&path, false, window, cx);
                    });
                    true
                }
                Err(error) => {
                    this.report(error, window, cx);
                    false
                }
            }
        });
        let title = t("dialog.new_note.title");
        self.prompt_name(title, initial, t("dialog.create"), None, accept, window, cx);
    }

    pub fn prompt_new_folder(
        &mut self,
        folder: Option<Option<VaultPath>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(fs) = self.fs(cx) else {
            return self.pick_vault(window, cx);
        };
        let folder = folder.unwrap_or_else(|| self.current_folder());
        let initial = fs.free_name(folder.as_ref(), &t("folder.untitled"), "");
        let accept: Accept = Rc::new(move |this, name, window, cx| {
            let Some(fs) = this.fs(cx) else { return true };
            match fs.create_folder(folder.as_ref(), name) {
                Ok(path) => {
                    this.refresh_tree(cx);
                    this.expand(&path, cx);
                    this.expanded_changed(cx);
                    true
                }
                Err(error) => {
                    this.report(error, window, cx);
                    false
                }
            }
        });
        let title = t("dialog.new_folder.title");
        self.prompt_name(title, initial, t("dialog.create"), None, accept, window, cx);
    }

    pub fn prompt_rename(
        &mut self,
        path: VaultPath,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = if is_dir { path.name() } else { path.stem() }.to_owned();
        let title = tf("dialog.rename.title", &[("name", &current)]);
        let accept: Accept =
            Rc::new(move |this, name, window, cx| this.rename(&path, name, is_dir, window, cx));
        self.prompt_name(title, current, t("dialog.rename"), None, accept, window, cx);
    }

    /// `true` quando o diálogo pode fechar.
    pub fn rename(
        &mut self,
        path: &VaultPath,
        name: &str,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(fs) = self.fs(cx) else { return true };
        match fs.rename_target(path, name, is_dir, &file_kinds(cx).extensions()) {
            Ok(target) => self.move_entry(path.clone(), target, window, cx),
            Err(error) => {
                self.report(error, window, cx);
                false
            }
        }
    }

    pub fn confirm_delete(
        &mut self,
        path: VaultPath,
        is_dir: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let name = if is_dir { path.name() } else { path.stem() }.to_owned();
        let body = t(if is_dir {
            "dialog.delete.folder"
        } else {
            "dialog.delete.note"
        });
        let workspace = cx.weak_entity();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let (workspace, path) = (workspace.clone(), path.clone());
            dialog
                .rounded(px(RADIUS_XL))
                .title(tf("dialog.delete.title", &[("name", &name)]))
                .description(body.clone())
                .button_props(
                    DialogButtonProps::default()
                        .ok_text(t("dialog.delete.confirm"))
                        .ok_variant(ButtonVariant::Danger)
                        .cancel_text(t("dialog.cancel"))
                        .cancel_variant(ButtonVariant::Ghost)
                        .show_cancel(true),
                )
                .on_ok(move |_, window, cx| {
                    workspace
                        .update(cx, |this, cx| this.delete(&path, window, cx))
                        .ok();
                    true
                })
        });
    }

    pub(crate) fn delete(&mut self, path: &VaultPath, window: &mut Window, cx: &mut Context<Self>) {
        let ids = self.tabs_under(path);
        // O que vai para a lixeira leva o texto mais recente.
        for id in &ids {
            if !self.save_tab(*id, window, cx) {
                return;
            }
        }
        self.trash_and_forget(path, &ids, window, cx);
    }

    /// Manda `path` para a lixeira e tira dele as abas, o histórico e o que mais
    /// o lembra. `false` quando a lixeira falhou (já avisado).
    pub(super) fn trash_and_forget(
        &mut self,
        path: &VaultPath,
        ids: &[u64],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(fs) = self.fs(cx) else { return true };
        if let Err(error) = fs.trash(path) {
            let message = tf("error.delete", &[("error", &cause(error))]);
            self.toast_error(message, window, cx);
            return false;
        }
        self.drop_tabs(ids, window, cx);
        for history in self.panes.histories_mut() {
            history.remove(path);
        }
        self.store
            .update(cx, |store, cx| store.retarget(path, None, cx));
        self.index.update(cx, |index, cx| {
            index.sync(Scope::Paths([path.clone()].into()), cx)
        });
        self.refresh_tree(cx);
        true
    }

    pub fn reveal(&mut self, path: &VaultPath, cx: &mut Context<Self>) {
        if let Some(full) = self.fs(cx).and_then(|fs| fs.absolute(path).ok()) {
            cx.reveal_path(&full);
        }
    }

    pub fn rename_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.active_path() {
            self.prompt_rename(path, false, window, cx);
        }
    }

    pub fn delete_active(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.active_path() {
            self.confirm_delete(path, false, window, cx);
        }
    }

    pub fn reveal_active(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = self.active_path() {
            self.reveal(&path, cx);
        }
    }

    /// Põe o caminho da nota em foco, relativo ao vault, na área de transferência.
    pub fn copy_active_path(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.active_path() else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(path.as_str().to_owned()));
        let message = tf("note.path_copied", &[("path", path.as_str())]);
        window.push_notification(Notification::info(message), cx);
    }

    /// Salvar, descartar ou desistir, antes de fechar o que não foi gravado.
    pub(crate) fn ask_unsaved(
        &mut self,
        ids: Vec<u64>,
        then: Then,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let names = ids
            .iter()
            .filter_map(|id| self.tab(*id).and_then(Tab::note))
            .map(|note| note.path.stem().to_owned())
            .collect::<Vec<_>>()
            .join(", ");
        let title = tf("unsaved.title", &[("name", &names)]);
        let then = Rc::new(RefCell::new(Some(then)));
        let workspace = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, _| {
            let save = {
                let (workspace, then, ids) = (workspace.clone(), then.clone(), ids.clone());
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    window.close_dialog(cx);
                    let Some(then) = then.borrow_mut().take() else {
                        return;
                    };
                    workspace
                        .update(cx, |this, cx| {
                            let mut all = true;
                            for id in &ids {
                                all &= this.save_tab(*id, window, cx);
                            }
                            if all {
                                then(this, window, cx);
                            }
                        })
                        .ok();
                }
            };
            let discard = {
                let (workspace, then, ids) = (workspace.clone(), then.clone(), ids.clone());
                move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                    window.close_dialog(cx);
                    let Some(then) = then.borrow_mut().take() else {
                        return;
                    };
                    workspace
                        .update(cx, |this, cx| {
                            this.discard_changes(&ids);
                            then(this, window, cx);
                        })
                        .ok();
                }
            };
            dialog
                .title(title.clone())
                .w(px(440.))
                .rounded(px(RADIUS_XL))
                .content(|content, _, cx| {
                    content.child(
                        div()
                            .text_color(cx.theme().muted_foreground)
                            .child(t("unsaved.body")),
                    )
                })
                .footer(
                    DialogFooter::new()
                        .child(
                            div().debug_selector(|| "cancel".to_owned()).child(
                                Button::new("cancel")
                                    .ghost()
                                    .label(t("dialog.cancel"))
                                    .on_click(|_, window, cx| window.close_dialog(cx)),
                            ),
                        )
                        .child(
                            div().debug_selector(|| "discard".to_owned()).child(
                                Button::new("discard")
                                    .danger()
                                    .label(t("unsaved.discard"))
                                    .on_click(discard),
                            ),
                        )
                        .child(
                            div().debug_selector(|| "save".to_owned()).child(
                                Button::new("save")
                                    .primary()
                                    .label(t("unsaved.save"))
                                    .on_click(save),
                            ),
                        ),
                )
        });
    }
}

/// O interruptor de um plugin. Desligar pergunta antes quando há algo em curso
/// ou quem dependa dele; ligar avisa o que foi ligado junto.
pub(crate) fn switch_plugin(id: &'static str, on: bool, window: &mut Window, cx: &mut App) {
    if on {
        let joined = plugins::turn_on(cx, id);
        if !joined.is_empty() {
            tell_joined(id, &joined, window, cx);
        }
        return;
    }
    match question_before_off(cx, id) {
        Some(question) => ask_before_off(id, question, window, cx),
        None => plugins::turn_off(cx, id),
    }
}

fn names(ids: &[&str]) -> String {
    let titles: Vec<SharedString> = ids.iter().map(|id| plugins::title(id)).collect();
    titles.join(", ")
}

/// A chave no singular ou no plural, pela quantidade de plugins citados.
fn counted(ids: &[&str], one: &'static str, other: &'static str) -> &'static str {
    if ids.len() == 1 { one } else { other }
}

/// Uma pergunta só: a do que está em curso, dizendo quem sai junto, ou a de
/// quem depende de `id`.
fn question_before_off(cx: &App, id: &str) -> Option<Question> {
    let others = plugins::needed_by(cx, id);
    let running = plugins::question(cx, id);
    if others.is_empty() {
        return running;
    }
    let (name, list) = (plugins::title(id), names(&others));
    let args = [("name", name.as_ref()), ("others", list.as_str())];
    if let Some(mut question) = running {
        let also = counted(&others, "plugin.ask.also.one", "plugin.ask.also.other");
        question.text = format!("{} {}", question.text, tf(also, &args)).into();
        return Some(question);
    }
    let text = counted(&others, "plugin.ask.text.one", "plugin.ask.text.other");
    let ok = counted(&others, "plugin.ask.ok.one", "plugin.ask.ok.other");
    Some(Question {
        title: tf("plugin.ask.title", &args),
        text: tf(text, &args),
        ok: t(ok),
        strong: None,
    })
}

fn ask_before_off(id: &'static str, question: Question, window: &mut Window, cx: &mut App) {
    let question = Rc::new(question);
    window.open_dialog(cx, move |dialog, _, cx| {
        let question = question.clone();
        dialog
            .w(zoomed(cx, QUESTION_WIDTH))
            .p(zoomed(cx, SPACE_5))
            .rounded(px(QUESTION_RADIUS))
            .bg(cx.theme().popover)
            .border_color(cx.theme().input)
            .close_button(false)
            .content(move |content, _, cx| content.child(question_body(id, &question, cx)))
            .on_ok(move |_, _, cx| {
                plugins::turn_off(cx, id);
                true
            })
    });
}

fn question_body(id: &'static str, question: &Question, cx: &App) -> Div {
    let theme = cx.theme();
    let strong = question.strong.as_ref().and_then(|strong| {
        let start = question.text.find(strong.as_ref())?;
        let style = HighlightStyle {
            color: Some(theme.foreground),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        Some((start..start + strong.len(), style))
    });
    let cancel = question_button("plugin-ask-cancel", cx)
        .ghost()
        .child(
            div()
                .text_color(theme.secondary_foreground)
                .child(t("dialog.cancel")),
        )
        .on_click(|_, window, cx| window.close_dialog(cx));
    let ok = question_button("plugin-ask-ok", cx)
        .primary()
        .font_semibold()
        .child(question.ok.clone())
        .on_click(move |_, window, cx| {
            window.close_dialog(cx);
            plugins::turn_off(cx, id);
        });
    div()
        .v_flex()
        .debug_selector(|| "plugin-ask".to_owned())
        .gap(zoomed(cx, SPACE_3))
        .child(
            DialogTitle::new()
                .text_size(zoomed(cx, TEXT_HEADING))
                .line_height(relative(CANVAS_LINE_HEIGHT))
                .child(question.title.clone()),
        )
        .child(
            div()
                .text_size(zoomed(cx, TEXT_BODY))
                .line_height(relative(PLUGIN_OFF_LINE_HEIGHT))
                .text_color(theme.secondary_foreground)
                .child(StyledText::new(question.text.clone()).with_highlights(strong)),
        )
        .child(
            div()
                .h_flex()
                .justify_end()
                .gap(zoomed(cx, SPACE_2))
                .mt(zoomed(cx, SPACE_2))
                .child(
                    div()
                        .debug_selector(|| "plugin-ask-cancel".to_owned())
                        .child(cancel),
                )
                .child(
                    div()
                        .debug_selector(|| "plugin-ask-ok".to_owned())
                        .child(ok),
                ),
        )
}

fn question_button(id: &'static str, cx: &App) -> Button {
    Button::new(id)
        .h(zoomed(cx, BUTTON_HEIGHT))
        .px(zoomed(cx, SPACE_3))
        .rounded(px(RADIUS_MD))
        .text_size(zoomed(cx, TEXT_BODY))
}

/// O aviso de que ligar `id` ligou também o que ele precisa.
fn tell_joined(id: &str, joined: &[&str], window: &mut Window, cx: &mut App) {
    let name = plugins::title(id);
    let text = counted(joined, "plugin.joined.text.one", "plugin.joined.text.other");
    let title = tf("plugin.joined.title", &[("name", &name)]);
    let text = tf(text, &[("others", &names(joined))]);
    let notice = Notification::new()
        .px(zoomed(cx, JOINED_PAD_X))
        .py(zoomed(cx, SPACE_3))
        .border_color(cx.theme().input)
        .content(move |_, _, cx| joined_body(title.clone(), text.clone(), cx).into_any_element());
    window.push_notification(notice, cx);
}

fn joined_body(title: SharedString, text: SharedString, cx: &App) -> Div {
    let muted = cx.theme().secondary_foreground;
    let icon = Icon::new(IconName::Blocks)
        .size(zoomed(cx, NOTICE_ICON))
        .flex_none()
        .text_color(muted);
    let title = div()
        .text_size(zoomed(cx, TEXT_BODY))
        .line_height(relative(CANVAS_LINE_HEIGHT))
        .font_semibold()
        .child(title);
    let text = div()
        .text_size(zoomed(cx, TEXT_SMALL))
        .line_height(relative(JOINED_LINE_HEIGHT))
        .text_color(muted)
        .child(text);
    div()
        .h_flex()
        .debug_selector(|| "plugin-joined".to_owned())
        .gap(zoomed(cx, NOTICE_GAP))
        .child(icon)
        .child(div().v_flex().flex_1().min_w_0().child(title).child(text))
}
