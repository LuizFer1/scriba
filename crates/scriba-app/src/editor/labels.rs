//! Textos visíveis do editor, preenchidos pelo app a partir das traduções.

use gpui_kit::SharedString;
use scriba_core::frontmatter::PropertyType;
use scriba_core::preview::CalloutKind;
use scriba_core::tasks::FieldKey;

/// Um texto vazio cai no que está escrito no arquivo (a chave ou o valor) ou,
/// nos botões, só no ícone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorLabels {
    pub due: SharedString,
    pub scheduled: SharedString,
    pub start: SharedString,
    pub created: SharedString,
    pub completion: SharedString,
    pub cancelled: SharedString,
    pub repeat: SharedString,
    pub priority: SharedString,
    pub id: SharedString,
    pub depends_on: SharedString,
    pub on_completion: SharedString,
    pub priority_lowest: SharedString,
    pub priority_low: SharedString,
    pub priority_medium: SharedString,
    pub priority_high: SharedString,
    pub priority_highest: SharedString,
    pub find: SharedString,
    pub replace: SharedString,
    pub previous: SharedString,
    pub next: SharedString,
    pub match_case: SharedString,
    pub replace_one: SharedString,
    pub replace_all: SharedString,
    pub close: SharedString,
    pub missing_link: SharedString,
    /// O botão que copia um bloco de código e o aviso depois de copiar.
    pub copy: SharedString,
    pub copied: SharedString,
    /// O nome de cada grupo de callout, na ordem de `CalloutKind::ALL`.
    pub callouts: [SharedString; 13],
    /// Valor que o editor não entende: edita-se na Fonte.
    pub source_only: SharedString,
    /// O menu da propriedade: renomear, remover, trocar o tipo, e o botão de acrescentar.
    pub menu: [SharedString; 4],
    /// O nome de cada tipo, na ordem de `PropertyType`.
    pub types: [SharedString; 6],
    /// O aviso de valor que não serve ao tipo: texto, número, caixa de
    /// marcação, data e data com hora (lista aceita qualquer valor lido).
    pub invalid: [SharedString; 5],
    /// O cabeçalho do bloco de propriedades e o convite do valor vazio.
    pub properties: SharedString,
    pub empty_value: SharedString,
}

impl EditorLabels {
    /// O nome traduzido de um grupo de callout.
    pub(super) fn callout(&self, kind: CalloutKind) -> SharedString {
        match self.callouts.get(kind as usize) {
            Some(label) if !label.is_empty() => label.clone(),
            _ => kind.name().into(),
        }
    }

    /// O aviso de um valor que não serve ao tipo registrado.
    pub(super) fn invalid(&self, ty: PropertyType) -> SharedString {
        let (at, key) = match ty {
            // Um valor lido sempre serve à lista; nunca chega aqui.
            PropertyType::Text | PropertyType::List => (0, "property.invalid.text"),
            PropertyType::Number => (1, "property.invalid.number"),
            PropertyType::Checkbox => (2, "property.invalid.checkbox"),
            PropertyType::Date => (3, "property.invalid.date"),
            PropertyType::Datetime => (4, "property.invalid.datetime"),
        };
        match &self.invalid[at] {
            label if !label.is_empty() => label.clone(),
            _ => key.into(),
        }
    }

    /// O texto de uma etiqueta de tarefa: rótulo e valor, sem quebrar no meio.
    pub(super) fn chip(&self, key: FieldKey, name: &str, value: &str) -> String {
        let label = match key {
            FieldKey::Due => &self.due,
            FieldKey::Scheduled => &self.scheduled,
            FieldKey::Start => &self.start,
            FieldKey::Created => &self.created,
            FieldKey::Completion => &self.completion,
            FieldKey::Cancelled => &self.cancelled,
            FieldKey::Repeat => &self.repeat,
            FieldKey::Priority => &self.priority,
            FieldKey::Id => &self.id,
            FieldKey::DependsOn => &self.depends_on,
            FieldKey::OnCompletion => &self.on_completion,
        };
        let label = if label.is_empty() { name } else { label };
        let value = match (key, value.to_ascii_lowercase().as_str()) {
            (FieldKey::Priority, "lowest") => or(&self.priority_lowest, value),
            (FieldKey::Priority, "low") => or(&self.priority_low, value),
            (FieldKey::Priority, "medium") => or(&self.priority_medium, value),
            (FieldKey::Priority, "high") => or(&self.priority_high, value),
            (FieldKey::Priority, "highest") => or(&self.priority_highest, value),
            _ => value,
        };
        format!("{label} {value}").trim().replace(' ', "\u{a0}")
    }
}

fn or<'a>(label: &'a str, written: &'a str) -> &'a str {
    if label.is_empty() { written } else { label }
}
