//! O frontmatter como propriedades: leitura para desenhar e edição por chave.
//! Cada mudança é uma edição do buffer (desfazer, autosave e `Changed`).

mod chips;
mod fields;
mod menu;
mod render;
mod unreadable;

use std::ops::Range;

use gpui_kit::*;
use scriba_core::frontmatter::{self, Property, PropertyType, Value};
use scriba_core::preview::{Unit, UnitKind};

use super::{EditorMode, MarkdownEditor, MarkdownEditorEvent};

/// O tipo registrado de uma chave, se houver.
pub(super) type TypeProvider = Box<dyn Fn(&str, &App) -> Option<PropertyType>>;

pub(super) use fields::PropertyFields;

/// Nome da chave que `add_properties` cria, com número se já existir.
const NEW_KEY: &str = "property";

/// As chaves do frontmatter, quando dá para mostrá-las como propriedades. Um
/// bloco vazio ou com linhas que não se entendem fica como texto.
pub(super) fn properties(source: &str, unit: &Unit) -> Option<Vec<Property>> {
    if unit.kind != UnitKind::Frontmatter {
        return None;
    }
    frontmatter::properties(&source[unit.range.clone()]).filter(|found| !found.is_empty())
}

/// O trecho de `old` que muda para virar `new`, sem o começo e o fim iguais.
fn changed_span(old: &str, new: &str) -> (Range<usize>, String) {
    let mut start = old
        .bytes()
        .zip(new.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    while !(old.is_char_boundary(start) && new.is_char_boundary(start)) {
        start -= 1;
    }
    let room = old.len().min(new.len()) - start;
    let mut tail = old
        .bytes()
        .rev()
        .zip(new.bytes().rev())
        .take(room)
        .take_while(|(a, b)| a == b)
        .count();
    while !(old.is_char_boundary(old.len() - tail) && new.is_char_boundary(new.len() - tail)) {
        tail -= 1;
    }
    let inserted = new.get(start..new.len() - tail).unwrap_or_default();
    (start..old.len() - tail, inserted.to_owned())
}

impl MarkdownEditor {
    /// Quem diz o tipo registrado de uma chave; sem provedor, nenhuma tem.
    pub fn set_property_type_provider(
        &mut self,
        provider: impl Fn(&str, &App) -> Option<PropertyType> + 'static,
    ) {
        self.property_types = Some(Box::new(provider));
    }

    /// Pede para registrar (ou, com `None`, esquecer) o tipo de uma chave.
    /// Emite [`MarkdownEditorEvent::PropertyTypeChanged`]; o texto não muda.
    pub fn set_property_type(
        &mut self,
        key: &str,
        ty: Option<PropertyType>,
        cx: &mut Context<Self>,
    ) {
        cx.emit(MarkdownEditorEvent::PropertyTypeChanged {
            key: key.to_owned(),
            ty,
        });
    }

    /// Grava (`Some`) ou remove (`None`) uma chave, criando o bloco se preciso.
    /// Um valor que o tipo registrado da chave não aceita não é gravado.
    pub fn set_property(&mut self, key: &str, value: Option<Value>, cx: &mut Context<Self>) {
        let accepted = value.as_ref().is_none_or(|value| {
            let ty = self
                .property_types
                .as_ref()
                .and_then(|types| types(key, cx));
            !key.is_empty() && ty.is_none_or(|ty| frontmatter::check(ty, value))
        });
        if accepted {
            self.rewrite_frontmatter(cx, |text| Some(frontmatter::set(text, key, value.as_ref())));
        }
    }

    /// Troca o nome de uma chave; um nome vazio ou já usado não muda nada.
    pub fn rename_property(&mut self, old: &str, new: &str, cx: &mut Context<Self>) {
        self.rewrite_frontmatter(cx, |text| frontmatter::rename(text, old, new));
    }

    /// Acrescenta uma chave vazia (criando o bloco numa nota sem frontmatter) e
    /// seleciona o nome dela.
    pub fn add_properties(&mut self, cx: &mut Context<Self>) {
        if self.mode == EditorMode::Reading {
            return;
        }
        let used = frontmatter::properties(self.buffer.text()).unwrap_or_default();
        let key = (1..)
            .map(|n| {
                if n == 1 {
                    NEW_KEY.to_owned()
                } else {
                    format!("{NEW_KEY}{n}")
                }
            })
            .find(|key| used.iter().all(|property| property.key != *key))
            .unwrap_or_default();
        self.set_property(&key, Some(Value::Scalar(String::new())), cx);
        if let Some(name) = self.key_range(&key) {
            self.select(name, cx);
        }
    }

    /// Reescreve o texto pela diferença mínima, numa edição só.
    fn rewrite_frontmatter(
        &mut self,
        cx: &mut Context<Self>,
        change: impl FnOnce(&str) -> Option<String>,
    ) {
        self.edit(cx, |buffer| {
            let Some(new) = change(buffer.text()).filter(|new| new != buffer.text()) else {
                return;
            };
            let span = changed_span(buffer.text(), &new);
            buffer.apply_edits(&[span]);
        });
    }

    /// Onde o nome da chave está escrito, no frontmatter.
    fn key_range(&self, key: &str) -> Option<Range<usize>> {
        let unit = self
            .units
            .first()
            .filter(|unit| unit.kind == UnitKind::Frontmatter)?;
        let mut at = unit.range.start;
        for line in self
            .buffer
            .text()
            .get(unit.range.clone())?
            .split_inclusive('\n')
        {
            if line
                .strip_prefix(key)
                .is_some_and(|rest| rest.starts_with(':'))
            {
                return Some(at..at + key.len());
            }
            at += line.len();
        }
        None
    }
}
