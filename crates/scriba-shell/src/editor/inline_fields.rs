//! Etiquetas dos campos `[nome:: valor]` das tarefas. O editor só as desenha;
//! quem entende os campos diz o que escrever.

use gpui_kit::*;
use scriba_core::preview::InlineField;

use super::MarkdownEditor;
use crate::plugins::{Registrar, is_on};

/// Como uma feature mostra os campos `[nome:: valor]` que entende.
#[derive(Clone, Copy)]
pub struct InlineFields {
    pub names: &'static [&'static str],
    pub chip: fn(&InlineField, &ChipContext) -> Chip,
}

pub struct ChipContext<'a> {
    /// A tarefa da linha está concluída.
    pub done: bool,
    /// `AAAA-MM-DD`; vazio se o app não disse.
    pub today: &'a str,
}

pub struct Chip {
    /// O texto da etiqueta, já com espaços que não quebram.
    pub text: String,
    /// Pinta a etiqueta como vencida.
    pub alert: bool,
}

struct Registered(&'static str, InlineFields);

impl Global for Registered {}

/// Diz como os editores do app mostram os campos.
pub fn register_inline_fields(cx: &mut Registrar, fields: InlineFields) {
    let owner = cx.owner();
    cx.set_global(Registered(owner, fields));
}

/// `None` também com o dono desligado.
pub(crate) fn registered_inline_fields(cx: &App) -> Option<InlineFields> {
    let &Registered(owner, fields) = cx.try_global()?;
    is_on(cx, owner).then_some(fields)
}

impl MarkdownEditor {
    /// Sem eles, os campos aparecem como estão escritos.
    pub fn set_inline_fields(&mut self, fields: Option<InlineFields>, cx: &mut Context<Self>) {
        self.inline_fields = fields;
        self.list.remeasure();
        cx.notify();
    }
}
