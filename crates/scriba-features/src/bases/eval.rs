//! Avaliação dos filtros de uma base sobre as linhas (uma por nota).
//!
//! Nenhum caminho daqui entra em pânico: valor de tipo errado é apenas
//! desigual e propriedade ausente é [`BaseValue::Null`].

use std::cmp::Ordering;

use jiff::civil::DateTime;

use super::expr::{CmpOp, Expr, ExprError, parse_expr};
use super::model::{Filter, PropertyRef};
use scriba_core::dates::When;
use scriba_core::frontmatter::{self, PropertyType, Value, parse_bool};
use scriba_core::links::NoteData;

/// Valor de uma propriedade, deduzido do frontmatter.
#[derive(Debug, Clone, PartialEq)]
pub enum BaseValue {
    Null,
    Bool(bool),
    Number(f64),
    Date(When),
    Text(String),
    List(Vec<BaseValue>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvalError {
    /// A expressão de uma folha não pôde ser lida.
    Expr(ExprError),
    /// `formula.x` ainda não é calculada.
    Unsupported(String),
}

/// Dados do arquivo que a nota sozinha não tem.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FileMeta {
    pub mtime: Option<DateTime>,
    pub ctime: Option<DateTime>,
    pub size: u64,
}

/// Uma nota vista pela base.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub path: String,
    /// Nome sem a extensão.
    pub name: String,
    pub folder: String,
    pub ext: String,
    pub mtime: Option<DateTime>,
    pub ctime: Option<DateTime>,
    pub size: u64,
    pub tags: Vec<String>,
    pub fields: Vec<(String, BaseValue)>,
}

impl Row {
    pub fn from_note(path: &str, note: &NoteData, meta: FileMeta) -> Self {
        let (folder, file) = path.rsplit_once('/').unwrap_or(("", path));
        let (name, ext) = file.rsplit_once('.').unwrap_or((file, ""));
        Self {
            path: path.to_string(),
            name: name.to_string(),
            folder: folder.to_string(),
            ext: ext.to_string(),
            mtime: meta.mtime,
            ctime: meta.ctime,
            size: meta.size,
            tags: note.all_tags(),
            fields: note
                .fields
                .iter()
                .map(|(key, value)| (key.clone(), BaseValue::from_field(key, value)))
                .collect(),
        }
    }

    pub fn field(&self, key: &str) -> BaseValue {
        let found = self.fields.iter().find(|(name, _)| name == key);
        found.map_or(BaseValue::Null, |(_, value)| value.clone())
    }

    fn file(&self, name: &str) -> BaseValue {
        let text = |s: &str| BaseValue::Text(s.to_string());
        let time =
            |t: Option<DateTime>| t.map_or(BaseValue::Null, |t| BaseValue::Date(When::DateTime(t)));
        match name {
            "name" => text(&self.name),
            "path" => text(&self.path),
            "folder" => text(&self.folder),
            "ext" => text(&self.ext),
            "size" => BaseValue::Number(self.size as f64),
            "mtime" => time(self.mtime),
            "ctime" => time(self.ctime),
            "tags" => BaseValue::List(self.tags.iter().map(|t| text(t)).collect()),
            _ => BaseValue::Null,
        }
    }

    fn has_tag(&self, wanted: &str) -> bool {
        let wanted = wanted.trim_start_matches('#').to_lowercase();
        self.tags.iter().any(|tag| {
            let tag = tag.to_lowercase();
            tag == wanted
                || tag
                    .strip_prefix(&wanted)
                    .is_some_and(|r| r.starts_with('/'))
        })
    }

    fn in_folder(&self, folder: &str) -> bool {
        let folder = folder.trim_matches('/');
        folder.is_empty()
            || self.folder == folder
            || self
                .folder
                .strip_prefix(folder)
                .is_some_and(|r| r.starts_with('/'))
    }
}

impl BaseValue {
    pub fn from_field(key: &str, value: &Value) -> Self {
        match value {
            Value::Unsupported => Self::Null,
            Value::List(items) => Self::List(
                items
                    .iter()
                    .map(|item| Self::from_scalar("", item))
                    .collect(),
            ),
            Value::Scalar(text) => Self::from_scalar(key, text),
        }
    }

    fn from_scalar(key: &str, text: &str) -> Self {
        let text = text.trim();
        if text.is_empty() {
            return Self::Null;
        }
        let as_text = || Self::Text(text.to_string());
        match frontmatter::infer(key, &Value::Scalar(text.to_string())) {
            PropertyType::Checkbox => parse_bool(text).map_or_else(as_text, Self::Bool),
            PropertyType::Number => text.parse().map_or_else(|_| as_text(), Self::Number),
            PropertyType::Date | PropertyType::Datetime => {
                When::parse(text).map_or_else(as_text, Self::Date)
            }
            PropertyType::Text | PropertyType::List => as_text(),
        }
    }

    fn truthy(&self) -> bool {
        match self {
            Self::Null => false,
            Self::Bool(b) => *b,
            Self::Number(n) => *n != 0.0,
            Self::Text(s) => !s.is_empty(),
            Self::List(items) => !items.is_empty(),
            Self::Date(_) => true,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        match self {
            Self::Null => true,
            Self::Text(s) => s.is_empty(),
            Self::List(items) => items.is_empty(),
            _ => false,
        }
    }

    pub(super) fn as_date(&self) -> Option<DateTime> {
        let when = match self {
            Self::Date(when) => *when,
            Self::Text(text) => When::parse(text.trim())?,
            _ => return None,
        };
        Some(match when {
            When::Date(date) => date.at(0, 0, 0, 0),
            When::DateTime(at) => at,
        })
    }
}

/// Ordem entre dois valores; `None` quando os tipos não se comparam.
pub(super) fn compare(a: &BaseValue, b: &BaseValue) -> Option<Ordering> {
    use BaseValue::{Bool, List, Null, Number, Text};
    match (a, b) {
        (Null, Null) => Some(Ordering::Equal),
        (Bool(x), Bool(y)) => Some(x.cmp(y)),
        (Number(x), Number(y)) => x.partial_cmp(y),
        (Text(x), Text(y)) if a.as_date().is_none() || b.as_date().is_none() => {
            Some(x.to_lowercase().cmp(&y.to_lowercase()))
        }
        (List(x), List(y)) => (x.len() == y.len()
            && x.iter()
                .zip(y)
                .all(|(i, j)| compare(i, j) == Some(Ordering::Equal)))
        .then_some(Ordering::Equal),
        _ => Some(a.as_date()?.cmp(&b.as_date()?)),
    }
}

fn eval_cmp(a: &BaseValue, op: CmpOp, b: &BaseValue) -> bool {
    let order = compare(a, b);
    match op {
        CmpOp::Eq => order == Some(Ordering::Equal),
        CmpOp::Ne => order != Some(Ordering::Equal),
        CmpOp::Gt => order == Some(Ordering::Greater),
        CmpOp::Ge => matches!(order, Some(Ordering::Greater | Ordering::Equal)),
        CmpOp::Lt => order == Some(Ordering::Less),
        CmpOp::Le => matches!(order, Some(Ordering::Less | Ordering::Equal)),
    }
}

fn contains(haystack: &BaseValue, needle: &BaseValue) -> bool {
    match (haystack, needle) {
        (BaseValue::List(items), _) => items
            .iter()
            .any(|item| compare(item, needle) == Some(Ordering::Equal)),
        (BaseValue::Text(text), BaseValue::Text(part)) => {
            text.to_lowercase().contains(&part.to_lowercase())
        }
        _ => false,
    }
}

/// Valor de uma propriedade na linha; fórmulas ainda não são calculadas.
pub(super) fn value_of(row: &Row, prop: &PropertyRef) -> Result<BaseValue, EvalError> {
    match prop {
        PropertyRef::Note(name) => Ok(row.field(name)),
        PropertyRef::File(name) => Ok(row.file(name)),
        PropertyRef::Formula(name) => Err(EvalError::Unsupported(format!("formula.{name}"))),
    }
}

fn eval_expr(expr: &Expr, row: &Row) -> Result<BaseValue, EvalError> {
    let truth = |e: &Expr| eval_expr(e, row).map(|v| v.truthy());
    Ok(match expr {
        Expr::Str(s) => BaseValue::Text(s.clone()),
        Expr::Num(n) => BaseValue::Number(*n),
        Expr::Bool(b) => BaseValue::Bool(*b),
        Expr::Null => BaseValue::Null,
        Expr::Prop(prop) => value_of(row, prop)?,
        Expr::Not(e) => BaseValue::Bool(!truth(e)?),
        Expr::And(a, b) => BaseValue::Bool(truth(a)? && truth(b)?),
        Expr::Or(a, b) => BaseValue::Bool(truth(a)? || truth(b)?),
        Expr::Cmp(a, op, b) => {
            BaseValue::Bool(eval_cmp(&eval_expr(a, row)?, *op, &eval_expr(b, row)?))
        }
        Expr::InFolder(folder) => BaseValue::Bool(row.in_folder(folder)),
        Expr::HasTag(tags) => BaseValue::Bool(tags.iter().any(|tag| row.has_tag(tag))),
        Expr::Contains(a, b) => BaseValue::Bool(contains(&eval_expr(a, row)?, &eval_expr(b, row)?)),
        Expr::IsEmpty(e) => BaseValue::Bool(eval_expr(e, row)?.is_empty()),
    })
}

/// Se a linha passa no filtro. `not:` é verdadeiro quando nenhum item vale.
pub fn eval_filter(filter: &Filter, row: &Row) -> Result<bool, EvalError> {
    match filter {
        Filter::And(items) => all(items, row, true),
        Filter::Or(items) => all(items, row, false),
        Filter::Not(items) => Ok(!all(items, row, false)?),
        Filter::Expr(text) => {
            let expr = parse_expr(text).map_err(EvalError::Expr)?;
            Ok(eval_expr(&expr, row)?.truthy())
        }
    }
}

/// `and` (`every = true`) ou `or` (`every = false`) sobre os itens.
fn all(items: &[Filter], row: &Row, every: bool) -> Result<bool, EvalError> {
    for item in items {
        if eval_filter(item, row)? != every {
            return Ok(!every);
        }
    }
    Ok(every)
}
