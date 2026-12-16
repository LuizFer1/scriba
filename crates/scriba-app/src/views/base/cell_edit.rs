//! Editar uma célula da tabela: o campo comum das propriedades abre sobre a
//! tabela, e confirmar grava a chave no frontmatter da nota da linha.

use gpui_kit::component::date_picker::{DatePicker, DatePickerEvent};
use gpui_kit::component::input::{Input, InputEvent};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, StyledExt as _, WindowExt as _};
use gpui_kit::*;
use scriba_core::bases::{BaseValue, input_value, write_cell};
use scriba_core::frontmatter::{self, PropertyType, Value};
use scriba_core::vault::VaultPath;

use super::BaseView;
use super::table::cell_text;
use crate::i18n::t;
use crate::property_field::Field;
use crate::workspace::fs::FsError;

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
    /// O texto da célula ao abrir; confirmar sem mudar não grava.
    initial: String,
    field: Field,
}

fn as_value(value: &BaseValue) -> Value {
    match value {
        BaseValue::List(items) => Value::List(items.iter().map(cell_text).collect()),
        other => Value::Scalar(cell_text(other)),
    }
}

fn toast(window: &mut Window, cx: &mut App, key: &str) {
    let message = Notification::error(t(key)).title(t("error.title"));
    window.push_notification(message, cx);
}

impl BaseView {
    /// Se uma edição está aberta. Para os testes.
    pub fn is_editing(&self) -> bool {
        self.edit.is_some()
    }

    /// Abre o campo da célula; colunas `file.*` e `formula.*` não abrem.
    pub fn begin_edit(
        &mut self,
        row: usize,
        col: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
        let text = cell_text(&target.value);
        let initial = text.clone();
        let field = Field::new(ty, &text, window, cx);
        if ty == PropertyType::List {
            field
                .state
                .update(cx, |state, cx| state.set_value(text, window, cx));
        }
        field.focus(window, cx);
        self.edit_events(&field, window, cx);
        let (key, label) = (target.key, target.label);
        self.edit = Some(CellEdit {
            path,
            key,
            label,
            initial,
            field,
        });
        cx.notify();
    }

    fn edit_events(&mut self, field: &Field, window: &mut Window, cx: &mut Context<Self>) {
        let input = cx.subscribe_in(&field.state, window, |this, _, event, window, cx| {
            if matches!(event, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                this.commit_edit(window, cx);
            }
        });
        let picker = field.picker.iter().map(|picker| {
            cx.subscribe_in(
                picker,
                window,
                |this, _, _: &DatePickerEvent, window, cx| this.commit_edit(window, cx),
            )
        });
        self.edit_subscriptions = std::iter::once(input).chain(picker).collect();
    }

    /// Descarta a edição sem gravar.
    pub fn cancel_edit(&mut self, cx: &mut Context<Self>) {
        self.edit_subscriptions.clear();
        if self.edit.take().is_some() {
            cx.notify();
        }
    }

    /// Escreve o texto do campo na nota da linha: no buffer da aba, se a nota
    /// está aberta (com desfazer), ou no disco. Se falha, avisa e fecha o campo.
    pub fn commit_edit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(edit) = self.edit.take() else {
            return;
        };
        self.edit_subscriptions.clear();
        let (ty, text) = (edit.field.ty, edit.field.text(cx));
        if text == edit.initial {
            return cx.notify();
        }
        if input_value(ty, &text).is_none() {
            return toast(window, cx, "base.edit_invalid");
        }
        let Some(workspace) = self.workspace.upgrade() else {
            return;
        };
        let key = edit.key;
        let result = workspace.update(cx, |workspace, cx| {
            let change =
                |note: &str| write_cell(note, &key, ty, &text).unwrap_or_else(|| note.to_owned());
            workspace.edit_note(&edit.path, change, window, cx)
        });
        match result {
            Ok(()) => cx.notify(),
            Err(FsError::Conflict) => toast(window, cx, "base.edit_blocked"),
            Err(_) => toast(window, cx, "base.edit_failed"),
        }
    }

    /// A barra com o campo da célula em edição, acima da tabela.
    pub(super) fn edit_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let edit = self.edit.as_ref()?;
        let border = cx.theme().border;
        let control = match &edit.field.picker {
            Some(picker) => DatePicker::new(picker).small().into_any_element(),
            None => Input::new(&edit.field.state).small().into_any_element(),
        };
        let bar = div()
            .h_flex()
            .flex_none()
            .gap_2()
            .px_2()
            .py_1()
            .border_b_1()
            .border_color(border)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.cancel_edit(cx);
                    cx.stop_propagation();
                }
            }))
            .child(edit.label.clone())
            .child(div().flex_1().child(control));
        Some(bar)
    }
}
