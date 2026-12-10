//! Edição de uma linha de tarefa.
//!
//! As funções recebem a linha (com ou sem quebra no fim, que é preservada) e
//! devolvem o texto novo. Se nada muda, a linha volta byte a byte igual. Se
//! muda, os campos em emoji viram Dataview (D44) e o resto fica como estava.

use std::collections::HashSet;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::ops::Range;

use jiff::civil::Date;

use super::model::{FieldKey, OnCompletion, Priority, Status, TaskError};
use super::recurrence::Recurrence;
use super::syntax::{self, FieldSpan, FieldSyntax, LineParts, Scan};

/// Define (`Some`) ou apaga (`None`, ou lista vazia) um campo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldEdit {
    Due(Option<Date>),
    Scheduled(Option<Date>),
    Start(Option<Date>),
    Created(Option<Date>),
    Completion(Option<Date>),
    Cancelled(Option<Date>),
    Repeat(Option<String>),
    Priority(Option<Priority>),
    Id(Option<String>),
    DependsOn(Vec<String>),
    OnCompletion(Option<OnCompletion>),
}

impl FieldEdit {
    fn key(&self) -> FieldKey {
        match self {
            Self::Due(_) => FieldKey::Due,
            Self::Scheduled(_) => FieldKey::Scheduled,
            Self::Start(_) => FieldKey::Start,
            Self::Created(_) => FieldKey::Created,
            Self::Completion(_) => FieldKey::Completion,
            Self::Cancelled(_) => FieldKey::Cancelled,
            Self::Repeat(_) => FieldKey::Repeat,
            Self::Priority(_) => FieldKey::Priority,
            Self::Id(_) => FieldKey::Id,
            Self::DependsOn(_) => FieldKey::DependsOn,
            Self::OnCompletion(_) => FieldKey::OnCompletion,
        }
    }

    /// Valor como vai para o arquivo; `None` apaga o campo.
    fn value(&self) -> Result<Option<String>, TaskError> {
        let invalid = TaskError::InvalidValue(self.key());
        let valid_id = |id: &String| {
            !id.is_empty()
                && id
                    .chars()
                    .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
        };
        Ok(match self {
            Self::Due(d)
            | Self::Scheduled(d)
            | Self::Start(d)
            | Self::Created(d)
            | Self::Completion(d)
            | Self::Cancelled(d) => d.map(|d| d.to_string()),
            Self::Repeat(rule) => match rule.as_deref().map(str::trim) {
                None | Some("") => None,
                Some(rule) if rule.contains(['[', ']', '\n', '\r', '`']) => return Err(invalid),
                Some(rule) => Some(rule.to_owned()),
            },
            Self::Priority(p) => p.map(|p| p.name().to_owned()),
            Self::Id(id) => match id {
                Some(id) if !valid_id(id) => return Err(invalid),
                id => id.clone(),
            },
            Self::DependsOn(ids) => {
                if !ids.iter().all(valid_id) {
                    return Err(invalid);
                }
                (!ids.is_empty()).then(|| ids.join(","))
            }
            Self::OnCompletion(action) => action.map(|a| a.name().to_owned()),
        })
    }

    /// A linha já está como a edição pede.
    fn is_noop(&self, scan: &Scan) -> bool {
        let key = self.key();
        let mut spans = scan.spans.iter().filter(|s| s.key == key).peekable();
        let Ok(value) = self.value() else {
            return false;
        };
        let Some(value) = value else {
            return spans.peek().is_none();
        };
        if spans.peek().is_none() {
            return false;
        }
        let fields = syntax::fields_of(scan);
        match self {
            Self::Due(d) => fields.due == *d,
            Self::Scheduled(d) => fields.scheduled == *d,
            Self::Start(d) => fields.start == *d,
            Self::Created(d) => fields.created == *d,
            Self::Completion(d) => fields.completion == *d,
            Self::Cancelled(d) => fields.cancelled == *d,
            Self::Repeat(_) => fields.repeat.as_deref() == Some(value.as_str()),
            Self::Priority(p) => fields.priority == *p,
            Self::Id(id) => fields.id == *id,
            Self::DependsOn(ids) => fields.depends_on == *ids,
            Self::OnCompletion(a) => fields.on_completion == *a,
        }
    }
}

fn bracket(key: FieldKey, value: &str) -> String {
    format!("[{}:: {value}]", key.name())
}

/// Texto atual do campo, já em Dataview.
fn as_dataview(body: &str, span: &FieldSpan) -> String {
    match span.syntax {
        FieldSyntax::Emoji => bracket(span.key, &span.value),
        FieldSyntax::Bracket | FieldSyntax::Paren => body[span.range.clone()].to_owned(),
    }
}

fn assemble(parts: &LineParts, line: &str, status: char, body: &str) -> String {
    let mut out = String::with_capacity(line.len() + 32);
    out.push_str(&line[..parts.status_at]);
    out.push(status);
    out.push(']');
    // Sem o espaço a linha deixaria de ser uma tarefa.
    if !body.is_empty() && !body.starts_with([' ', '\t']) {
        out.push(' ');
    }
    out.push_str(body);
    out.push_str(parts.eol);
    out
}

fn rewrite(
    line: &str,
    status: Option<char>,
    edits: &[FieldEdit],
    drop_block_id: bool,
) -> Result<String, TaskError> {
    let parts = syntax::split_line(line).ok_or(TaskError::NotATask)?;
    let scan = syntax::scan(parts.body);
    let status = status.unwrap_or(parts.status);
    for edit in edits {
        edit.value()?;
    }
    let edits: Vec<&FieldEdit> = edits.iter().filter(|e| !e.is_noop(&scan)).collect();
    let drop_block_id = drop_block_id && scan.block_id.is_some();
    if edits.is_empty() && status == parts.status && !drop_block_id {
        return Ok(line.to_owned());
    }

    // O que fazer com cada trecho: `None` apaga.
    let mut changes: Vec<(Range<usize>, Option<String>)> = scan
        .spans
        .iter()
        .map(|s| (s.range.clone(), Some(as_dataview(parts.body, s))))
        .collect();
    let mut appended = Vec::new();
    for edit in edits {
        let key = edit.key();
        let value = edit.value()?;
        let mut targets = (0..scan.spans.len()).filter(|&i| scan.spans[i].key == key);
        match value {
            None => targets.for_each(|i| changes[i].1 = None),
            Some(value) => match targets.next() {
                Some(first) => {
                    changes[first].1 = Some(bracket(key, &value));
                    // As dependências somam todos os campos; os repetidos saem.
                    if key == FieldKey::DependsOn {
                        targets.for_each(|i| changes[i].1 = None);
                    }
                }
                None => appended.push(bracket(key, &value)),
            },
        }
    }
    if drop_block_id && let Some(range) = scan.block_id.clone() {
        changes.push((range, None));
    }

    let mut body = String::new();
    let mut at = 0;
    for (range, text) in changes {
        body.push_str(&parts.body[at..range.start]);
        match text {
            Some(text) => body.push_str(&text),
            None => body.truncate(body.trim_end_matches([' ', '\t']).len()),
        }
        at = range.end;
    }
    body.push_str(&parts.body[at..]);

    if !appended.is_empty() {
        // Antes do block-id e dos espaços finais, que têm de continuar no fim.
        let tail_at = match syntax::scan(&body).block_id {
            Some(range) => body[..range.start].trim_end().len(),
            None => body.trim_end().len(),
        };
        let tail = body.split_off(tail_at);
        for field in appended {
            body.push(' ');
            body.push_str(&field);
        }
        body.push_str(&tail);
    }
    Ok(assemble(&parts, line, status, &body))
}

pub fn set_fields(line: &str, edits: &[FieldEdit]) -> Result<String, TaskError> {
    rewrite(line, None, edits, false)
}

/// Troca a descrição. Os campos vão para depois dela, e o block-id para o fim.
pub fn set_description(line: &str, description: &str) -> Result<String, TaskError> {
    if description.contains(['\n', '\r']) {
        return Err(TaskError::InvalidDescription);
    }
    let parts = syntax::split_line(line).ok_or(TaskError::NotATask)?;
    let scan = syntax::scan(parts.body);
    let description = description.trim();
    if description == syntax::description_of(parts.body, &scan) {
        return Ok(line.to_owned());
    }
    let mut body = format!(" {description}");
    let fields = scan.spans.iter().map(|s| as_dataview(parts.body, s));
    let block_id = scan.block_id.clone().map(|r| parts.body[r].to_owned());
    for piece in fields.chain(block_id) {
        if !body.ends_with(' ') {
            body.push(' ');
        }
        body.push_str(&piece);
    }
    Ok(assemble(&parts, line, parts.status, &body))
}

/// Resultado de uma mudança de estado.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatusChange {
    /// A tarefa alterada.
    pub line: String,
    /// Próxima ocorrência, a gravar na linha de baixo (D34).
    pub next: Option<String>,
    /// Regra que não deu para aplicar: nenhuma ocorrência foi criada.
    pub unsupported_rule: Option<String>,
    /// A tarefa concluída pede `onCompletion:: delete`. A linha não é apagada
    /// aqui; quem chama decide.
    pub delete_requested: bool,
}

impl StatusChange {
    /// Linhas que substituem a original, na ordem.
    pub fn into_lines(self) -> Vec<String> {
        std::iter::once(self.line).chain(self.next).collect()
    }
}

/// Alterna entre feita e por fazer. Cancelada volta a ficar por fazer.
pub fn toggle_status(line: &str, today: Date) -> Result<StatusChange, TaskError> {
    let parts = syntax::split_line(line).ok_or(TaskError::NotATask)?;
    let status = if Status::from_char(parts.status).is_open() {
        Status::Done
    } else {
        Status::Todo
    };
    set_status(line, status, today)
}

pub fn set_status(line: &str, status: Status, today: Date) -> Result<StatusChange, TaskError> {
    let parts = syntax::split_line(line).ok_or(TaskError::NotATask)?;
    let mut change = StatusChange {
        line: line.to_owned(),
        next: None,
        unsupported_rule: None,
        delete_requested: false,
    };
    // `Custom` com um caractere reservado vira o estado correspondente.
    let status = Status::from_char(status.to_char());
    if matches!(status.to_char(), '[' | ']' | '\n' | '\r' | '\t') {
        return Err(TaskError::NotATask);
    }
    if Status::from_char(parts.status) == status {
        return Ok(change);
    }
    let (completion, cancelled) = match status {
        Status::Done => (Some(today), None),
        Status::Cancelled => (None, Some(today)),
        _ => (None, None),
    };
    change.line = rewrite(
        line,
        Some(status.to_char()),
        &[
            FieldEdit::Completion(completion),
            FieldEdit::Cancelled(cancelled),
        ],
        false,
    )?;

    if status == Status::Done {
        let fields = syntax::fields_of(&syntax::scan(parts.body));
        change.delete_requested = fields.on_completion == Some(OnCompletion::Delete);
        if let Some(rule) = fields.repeat {
            match next_occurrence(&change.line, &rule, today) {
                Some(next) => change.next = Some(next),
                None => change.unsupported_rule = Some(rule),
            }
        }
    }
    Ok(change)
}

/// Monta a próxima ocorrência a partir da linha já concluída. A data de
/// referência é o prazo, senão o agendamento, senão o início; as outras mantêm
/// a distância em dias até ela. Sem datas, a nova tarefa também não tem.
fn next_occurrence(line: &str, rule: &str, today: Date) -> Option<String> {
    let recurrence = Recurrence::parse(rule)?;
    let fields = syntax::fields_of(&syntax::scan(syntax::split_line(line)?.body));
    // Sem `id` nem dependências: um `id` repetido corromperia o grafo.
    let mut edits = vec![
        FieldEdit::Completion(None),
        FieldEdit::Cancelled(None),
        FieldEdit::Id(None),
        FieldEdit::DependsOn(Vec::new()),
    ];
    if fields.created.is_some() {
        edits.push(FieldEdit::Created(Some(today)));
    }
    if let Some(reference) = fields.due.or(fields.scheduled).or(fields.start) {
        let base = if recurrence.when_done {
            today
        } else {
            reference
        };
        let next = recurrence.next_date(base)?;
        edits.extend(
            recurrence
                .pinned(base, next)
                .map(|rule| FieldEdit::Repeat(Some(rule))),
        );
        let shift = |date: Option<Date>| -> Option<Option<Date>> {
            match date {
                None => Some(None),
                Some(date) => {
                    let delta = date.since(reference).ok()?;
                    next.checked_add(delta).ok().map(Some)
                }
            }
        };
        // Datas ausentes ficam de fora, para não apagar valores inválidos.
        let due = shift(fields.due)?;
        let scheduled = shift(fields.scheduled)?;
        let start = shift(fields.start)?;
        edits.extend(due.map(|d| FieldEdit::Due(Some(d))));
        edits.extend(scheduled.map(|d| FieldEdit::Scheduled(Some(d))));
        edits.extend(start.map(|d| FieldEdit::Start(Some(d))));
    }
    rewrite(line, Some(' '), &edits, true).ok()
}

const ID_ALPHABET: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789";

fn id_from(mut bits: u64) -> String {
    (0..6)
        .map(|_| {
            let c = ID_ALPHABET[(bits % 36) as usize];
            bits /= 36;
            char::from(c)
        })
        .collect()
}

fn unused_id(existing: &HashSet<String>, mut random: impl FnMut() -> u64) -> String {
    loop {
        let id = id_from(random());
        if !existing.contains(&id) {
            return id;
        }
    }
}

/// `id` novo de 6 caracteres `[a-z0-9]`, fora de `existing`.
pub fn new_id(existing: &HashSet<String>) -> String {
    // `RandomState` tem chave aleatória: dispensa um crate só para isso.
    let state = RandomState::new();
    let mut counter = 0u64;
    unused_id(existing, move || {
        counter += 1;
        let mut hasher = state.build_hasher();
        hasher.write_u64(counter);
        hasher.finish()
    })
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    const TODAY: Date = date(2026, 12, 9);

    fn complete(line: &str) -> StatusChange {
        set_status(line, Status::Done, TODAY).expect("é tarefa")
    }

    fn fields(line: &str, edit: FieldEdit) -> String {
        set_fields(line, &[edit]).expect("edição válida")
    }

    #[test]
    fn toggle_sets_and_removes_completion() {
        let done = toggle_status("  * [ ]  Ação  ^b1\r\n", TODAY).expect("é tarefa");
        assert_eq!(
            done.line,
            "  * [x]  Ação [completion:: 2026-12-09]  ^b1\r\n"
        );
        let reopened = toggle_status(&done.line, TODAY).expect("é tarefa");
        assert_eq!(reopened.line, "  * [ ]  Ação  ^b1\r\n");
    }

    #[test]
    fn cancelled_and_other_statuses() {
        let cancelled = set_status("- [ ] a", Status::Cancelled, TODAY).expect("é tarefa");
        assert_eq!(cancelled.line, "- [-] a [cancelled:: 2026-12-09]");
        let doing = set_status(&cancelled.line, Status::InProgress, TODAY).expect("é tarefa");
        assert_eq!(doing.line, "- [/] a");
    }

    #[test]
    fn same_status_or_value_does_not_rewrite() {
        let line = "- [X] a \u{1F4C5} 2026-12-15 \u{23EB}";
        assert_eq!(complete(line).line, line);
        assert_eq!(fields(line, FieldEdit::Due(Some(date(2026, 12, 15)))), line);
        assert_eq!(
            fields(line, FieldEdit::Priority(Some(Priority::High))),
            line
        );
        assert_eq!(fields(line, FieldEdit::Id(None)), line);
        assert_eq!(set_description(line, " a ").expect("é tarefa"), line);
    }

    #[test]
    fn set_replace_and_clear_fields() {
        let line = "- [ ] a (due:: 2026-12-15) [foo:: bar] fim";
        assert_eq!(
            fields(line, FieldEdit::Due(Some(date(2027, 1, 2)))),
            "- [ ] a [due:: 2027-01-02] [foo:: bar] fim"
        );
        assert_eq!(
            fields(line, FieldEdit::Due(None)),
            "- [ ] a [foo:: bar] fim"
        );
        assert_eq!(
            fields("- [ ]", FieldEdit::Priority(Some(Priority::Low))),
            "- [ ] [priority:: low]"
        );
        assert_eq!(
            fields("- [ ] [id:: z]texto", FieldEdit::Id(None)),
            "- [ ] texto"
        );
        assert_eq!(
            fields(
                "> 1. [ ] a [dependsOn:: x] [dependsOn:: y]\n",
                FieldEdit::DependsOn(vec!["x".into(), "y".into(), "z".into()])
            ),
            "> 1. [ ] a [dependsOn:: x,y,z]\n"
        );
    }

    #[test]
    fn invalid_values_are_refused() {
        for edit in [
            FieldEdit::Id(Some("a b".into())),
            FieldEdit::DependsOn(vec!["a,b".into()]),
            FieldEdit::Repeat(Some("x]".into())),
        ] {
            let key = edit.key();
            assert_eq!(
                set_fields("- [ ] a", &[edit]),
                Err(TaskError::InvalidValue(key))
            );
        }
        assert_eq!(set_fields("texto", &[]), Err(TaskError::NotATask));
        assert_eq!(
            set_description("- [ ] a", "b\nc"),
            Err(TaskError::InvalidDescription)
        );
        assert_eq!(
            set_status("- [ ] a", Status::Custom(']'), TODAY),
            Err(TaskError::NotATask)
        );
    }

    #[test]
    fn editing_emoji_converts_the_whole_line() {
        let line = "- [ ] ação \u{1F680} \u{23EB} \u{1F501} every week \u{1F4C5} 2026-12-15 \
                    \u{26D4} a1,b2 [x:: y] #casa ^bk\r\n";
        assert_eq!(
            fields(line, FieldEdit::Id(Some("q1w2e3".into()))),
            "- [ ] ação \u{1F680} [priority:: high] [repeat:: every week] [due:: 2026-12-15] \
             [dependsOn:: a1,b2] [x:: y] #casa [id:: q1w2e3] ^bk\r\n"
        );
    }

    #[test]
    fn conversion_preserves_every_emoji_field() {
        use crate::tasks::{Format, parse_note};
        use std::path::Path;

        let line = "- [ ] Fazer \u{23EB} \u{1F501} every month on the 15th \u{2795} 2026-12-01 \
                    \u{1F6EB} 2026-12-02 \u{23F3}\u{FE0F} 2026-12-03 \u{1F4C5} 2026-12-04 \
                    \u{2705} 2026-12-05 \u{274C} 2026-12-06 \u{1F194} abc123 \u{26D4} d1, e2 \
                    \u{1F3C1} keep";
        let edited = set_description(line, "Feito").expect("é tarefa");
        let parse = |text: &str| parse_note(Path::new("n.md"), text).remove(0);
        let (before, after) = (parse(line), parse(&edited));
        assert_eq!(after.format, Format::Dataview, "{edited}");
        assert_eq!(after.description, "Feito");
        assert_eq!(after.fields, before.fields);
        assert!(!edited.contains('\u{FE0F}'), "{edited}");
    }

    #[test]
    fn conversion_keeps_invalid_values() {
        assert_eq!(
            complete("- [ ] a \u{1F4C5} 2026-13-45").line,
            "- [x] a [due:: 2026-13-45] [completion:: 2026-12-09]"
        );
    }

    #[test]
    fn set_description_keeps_fields_and_block_id() {
        let line = "- [ ] velho \u{1F4C5} 2026-12-15 ^b";
        assert_eq!(
            set_description(line, "novo texto").expect("é tarefa"),
            "- [ ] novo texto [due:: 2026-12-15] ^b"
        );
        assert_eq!(
            set_description("- [ ] a [id:: k]", "").expect("é tarefa"),
            "- [ ] [id:: k]"
        );
    }

    #[test]
    fn recurring_returns_completed_and_next() {
        let change = complete(
            "    - [ ] Regar [repeat:: every week] [start:: 2026-12-08] \
             [scheduled:: 2026-12-09] [due:: 2026-12-10] [id:: aaa] [dependsOn:: b] \
             [created:: 2026-01-01] ^bl\r\n",
        );
        assert_eq!(
            change.line,
            "    - [x] Regar [repeat:: every week] [start:: 2026-12-08] \
             [scheduled:: 2026-12-09] [due:: 2026-12-10] [id:: aaa] [dependsOn:: b] \
             [created:: 2026-01-01] [completion:: 2026-12-09] ^bl\r\n"
        );
        assert_eq!(
            change.next.as_deref(),
            Some(
                "    - [ ] Regar [repeat:: every week] [start:: 2026-12-15] \
                 [scheduled:: 2026-12-16] [due:: 2026-12-17] [created:: 2026-12-09]\r\n"
            )
        );
    }

    #[test]
    fn recurrence_when_done_counts_from_today() {
        let change = complete(
            "- [ ] a \u{1F501} every 3 days when done \u{23F3} 2026-11-01 \u{1F4C5} 2026-11-05",
        );
        assert_eq!(
            change.next.as_deref(),
            Some(
                "- [ ] a [repeat:: every 3 days when done] [scheduled:: 2026-12-08] \
                 [due:: 2026-12-12]"
            )
        );
    }

    #[test]
    fn recurrence_month_end_and_reference_order() {
        let next = |line: &str| complete(line).next.expect("recorrente");
        // O mês curto leva o dia original para a regra; a ocorrência seguinte
        // volta a ele.
        let february = next("- [ ] a [repeat:: every month] [due:: 2027-01-31]");
        assert_eq!(
            february,
            "- [ ] a [repeat:: every month on the 31st] [due:: 2027-02-28]"
        );
        assert_eq!(
            next(&february),
            "- [ ] a [repeat:: every month on the 31st] [due:: 2027-03-31]"
        );
        // Sem prazo, o agendamento é a referência.
        assert_eq!(
            next("- [ ] a [repeat:: every day] [start:: 2026-12-01] [scheduled:: 2026-12-03]"),
            "- [ ] a [repeat:: every day] [start:: 2026-12-02] [scheduled:: 2026-12-04]"
        );
        assert_eq!(
            next("- [ ] a [repeat:: every day]"),
            "- [ ] a [repeat:: every day]"
        );
        // Um valor inválido não é apagado na nova ocorrência.
        assert_eq!(
            next("- [ ] a [repeat:: every day] [due:: logo] [start:: 2026-12-01]"),
            "- [ ] a [repeat:: every day] [due:: logo] [start:: 2026-12-02]"
        );
    }

    #[test]
    fn unsupported_rule_and_on_completion() {
        let change = complete("- [ ] a [repeat:: every full moon] [onCompletion:: delete]");
        assert_eq!(change.next, None);
        assert_eq!(change.unsupported_rule.as_deref(), Some("every full moon"));
        assert!(change.delete_requested);
        assert!(change.line.starts_with("- [x] a"));
    }

    #[test]
    fn cancelling_a_recurring_task_creates_nothing() {
        let change =
            set_status("- [ ] a [repeat:: every day]", Status::Cancelled, TODAY).expect("é tarefa");
        assert_eq!(change.next, None);
    }

    #[test]
    fn ids_are_short_and_avoid_collisions() {
        let id = new_id(&HashSet::new());
        assert_eq!(id.len(), 6);
        assert!(id.bytes().all(|b| ID_ALPHABET.contains(&b)));

        let existing = HashSet::from([id_from(1), id_from(2)]);
        let mut values = [1, 2, 3].into_iter();
        let fresh = unused_id(&existing, || values.next().unwrap_or(4));
        assert_eq!(fresh, id_from(3));
    }
}
