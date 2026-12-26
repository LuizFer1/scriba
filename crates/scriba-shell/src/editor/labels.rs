//! Textos visíveis do editor, preenchidos pelo app a partir das traduções.

use gpui_kit::SharedString;
use scriba_core::frontmatter::PropertyType;
use scriba_core::preview::CalloutKind;

/// Um texto vazio cai no que está escrito no arquivo (a chave ou o valor) ou,
/// nos botões, só no ícone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorLabels {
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
}
