//! Como os campos das tarefas aparecem no editor.

use scriba_core::preview::{self, InlineField};
use scriba_features::tasks::FieldKey;

use scriba_shell::editor::{Chip, ChipContext, InlineFields};
use scriba_shell::i18n::t;

pub(crate) const INLINE_FIELDS: InlineFields = InlineFields {
    names: &FieldKey::NAMES,
    chip,
};

/// Rótulo e valor traduzidos, sem quebrar no meio. Vencido é o prazo passado
/// de uma tarefa aberta.
fn chip(field: &InlineField, context: &ChipContext) -> Chip {
    let key = FieldKey::named(&field.name);
    let label = key.map_or_else(|| field.name.clone().into(), |key| t(label_key(key)));
    let level = field.value.to_ascii_lowercase();
    let value = match (key, level.as_str()) {
        (Some(FieldKey::Priority), "lowest" | "low" | "medium" | "high" | "highest") => {
            t(&["editor.priority_", &level].concat())
        }
        _ => field.value.clone().into(),
    };
    Chip {
        text: format!("{label} {value}").trim().replace(' ', "\u{a0}"),
        alert: key == Some(FieldKey::Due)
            && !context.done
            && preview::is_past(&field.value, context.today),
    }
}

fn label_key(key: FieldKey) -> &'static str {
    match key {
        FieldKey::Due => "editor.due",
        FieldKey::Scheduled => "editor.scheduled",
        FieldKey::Start => "editor.start",
        FieldKey::Created => "editor.created",
        FieldKey::Completion => "editor.completion",
        FieldKey::Cancelled => "editor.cancelled",
        FieldKey::Repeat => "editor.repeat",
        FieldKey::Priority => "editor.priority",
        FieldKey::Id => "editor.id",
        FieldKey::DependsOn => "editor.depends_on",
        FieldKey::OnCompletion => "editor.on_completion",
    }
}
