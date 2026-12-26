//! Editar uma célula da tabela: o campo comum das propriedades abre sobre a
//! tabela, e confirmar grava a chave no frontmatter da nota da linha.

use std::mem;

use gpui_kit::component::date_picker::DatePickerEvent;
use gpui_kit::component::input::{Input, InputEvent};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _};
use gpui_kit::*;
use scriba_core::frontmatter::{self, PropertyType, Value, input_value};
use scriba_core::vault::VaultPath;
use scriba_features::bases::{BaseValue, write_cell};

use super::BaseView;
use super::table::cell_text;
use scriba_shell::i18n::t;
use scriba_shell::property_field::Field;
use scriba_shell::workspace::fs::FsError;

/// A célula que o usuário pode editar: a nota, a chave e o valor de agora.
pub struct CellTarget {
    pub path: String,
    pub key: String,
    pub label: String,
    pub value: BaseValue,
}

/// A célula em edição: o campo e o que é preciso para gravar.
pub struct CellEdit {
    path: VaultPath,
    key: String,
    label: String,
    field: Field,
    /// O foco da barra: sair dele (e dos seus controles) confirma.
    focus: FocusHandle,
    /// O foco no campo só vale depois da primeira pintura da barra: antes, sair
    /// dele não seria notado.
    focus_pending: bool,
}

fn as_value(value: &BaseValue) -> Value {
    match value {
        BaseValue::List(items) => Value::List(items.iter().map(cell_text).collect()),
        other => Value::Scalar(cell_text(other)),
    }
}

impl BaseView {
    /// Se uma edição está aberta. Para os testes.
    pub fn is_editing(&self) -> bool {
        self.edit.is_some()
    }

    /// Seleciona a célula, como um clique. Para os testes.
    pub fn select_cell(&mut self, row: usize, col: usize, cx: &mut Context<Self>) {
        let table = self.table.clone();
        table.update(cx, |table, cx| table.set_selected_cell(row, col, cx));
    }

    /// Escolhe a primeira célula se o foco chegou antes das linhas.
    pub(super) fn select_first_cell(&mut self, cx: &mut App) {
        let filled = !self.table.read(cx).delegate().texts().is_empty();
        if self.select_first && filled {
            self.select_first = false;
            self.table
                .update(cx, |table, cx| table.set_selected_cell(0, 0, cx));
        }
    }

    /// A célula selecionada. Para os testes.
    pub fn selected_cell(&self, cx: &App) -> Option<(usize, usize)> {
        self.table.read(cx).selected_cell()
    }

    /// Abre o campo da célula; colunas `file.*` e `formula.*` não abrem e a
    /// caixa de seleção alterna o valor direto.
    pub fn begin_edit(
        &mut self,
        row: usize,
        col: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.interactive {
            return;
        }
        let Some(target) = self.table.read(cx).delegate().target(row, col) else {
            return;
        };
        let Ok(path) = VaultPath::new(&target.path) else {
            return;
        };
        let value = as_value(&target.value);
        let ty = self
            .store
            .read(cx)
            .type_of(&target.key)
            .unwrap_or_else(|| frontmatter::infer(&target.key, &value));
        if ty == PropertyType::Checkbox {
            let toggled = (!matches!(target.value, BaseValue::Bool(true))).to_string();
            self.write_and_report(&path, &target.key, ty, &toggled, window, cx);
            return;
        }
        let text = cell_text(&target.value);
        let mut field = Field::new(ty, &text, window, cx);
        if ty == PropertyType::List {
            field
                .state
                .update(cx, |state, cx| state.set_value(text, window, cx));
        }
        let focus = cx.focus_handle();
        field.subscriptions = self.edit_events(&field, &focus, window, cx);
        let (key, label) = (target.key, target.label);
        self.edit = Some(CellEdit {
            path,
            key,
            label,
            field,
            focus,
            focus_pending: true,
        });
        cx.notify();
    }

    fn edit_events(
        &mut self,
        field: &Field,
        focus: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Subscription> {
        let input = cx.subscribe_in(&field.state, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.commit_edit(true, window, cx);
            }
        });
        // O foco foi para outro lugar (a data da data-hora ainda é a barra):
        // confirma sem tomar o foco de volta.
        let leave = cx.on_focus_out(focus, window, |this, _, window, cx| {
            this.commit_edit(false, window, cx)
        });
        let picker = field.picker.iter().map(|picker| {
            cx.subscribe_in(
                picker,
                window,
                |this, _, _: &DatePickerEvent, window, cx| this.commit_edit(true, window, cx),
            )
        });
        [input, leave].into_iter().chain(picker).collect()
    }

    /// Descarta a edição sem gravar e devolve o foco à tabela.
    pub fn cancel_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.edit.take().is_some() {
            self.focus_table(window, cx);
            cx.notify();
        }
    }

    /// Leva o foco do teclado à tabela, para as setas moverem a célula; sem
    /// célula escolhida, a primeira é a ativa (assim que houver linhas).
    pub fn focus_table(&mut self, window: &mut Window, cx: &mut App) {
        self.select_first = self.table.read(cx).selected_cell().is_none();
        self.select_first_cell(cx);
        let handle = self.table.read(cx).focus_handle(cx);
        window.focus(&handle, cx);
    }

    /// Escreve o texto do campo na nota da linha: no buffer da aba, se a nota
    /// está aberta (com desfazer), ou no disco. Se falha, avisa e fecha o campo.
    pub fn commit_edit(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.edit.take() else {
            return;
        };
        let field = &edit.field;
        let (ty, text) = (field.ty, field.text(cx));
        // Sem mudança, nada de gravar: compara com o texto canônico do tipo.
        let canonical = frontmatter::format(ty, &field.original);
        if canonical.as_deref().unwrap_or(&field.original) != text {
            self.write_and_report(&edit.path, &edit.key, ty, &text, window, cx);
        }
        if refocus {
            self.focus_table(window, cx);
        }
        cx.notify();
    }

    /// Grava o valor e, se falha, avisa com um aviso.
    fn write_and_report(
        &self,
        path: &VaultPath,
        key: &str,
        ty: PropertyType,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let message = if input_value(ty, text).is_none() {
            Some("base.edit_invalid")
        } else {
            let result = workspace.update(cx, |workspace, cx| {
                let change =
                    |note: &str| write_cell(note, key, ty, text).unwrap_or_else(|| note.to_owned());
                workspace.edit_note(path, change, window, cx)
            });
            match result {
                Ok(()) => None,
                Err(FsError::Conflict) => Some("base.edit_blocked"),
                Err(_) => Some("base.edit_failed"),
            }
        };
        if let Some(message) = message {
            workspace.update(cx, |workspace, cx| {
                workspace.toast_error(t(message), window, cx)
            });
        }
    }

    /// Depois da pintura da barra, põe o foco no campo (uma vez por edição).
    pub(super) fn focus_new_edit(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self
            .edit
            .as_mut()
            .is_some_and(|e| mem::take(&mut e.focus_pending))
        {
            cx.defer_in(window, |this, window, cx| {
                if let Some(edit) = &this.edit {
                    edit.field.focus(window, cx);
                }
            });
        }
    }

    /// A barra com o campo da célula em edição, acima da tabela.
    pub(super) fn edit_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let edit = self.edit.as_ref()?;
        let border = cx.theme().border;
        let control = match edit.field.picker {
            Some(_) => edit.field.date_editor(0),
            None => Input::new(&edit.field.state).small().into_any_element(),
        };
        let bar = div()
            .track_focus(&edit.focus)
            .h_flex()
            .flex_none()
            .gap_2()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(border)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "escape" {
                    this.cancel_edit(window, cx);
                    cx.stop_propagation();
                }
            }))
            .child(edit.label.clone())
            .child(div().flex_1().child(control));
        Some(bar)
    }
}
