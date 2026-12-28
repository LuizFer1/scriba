//! Reescreve um JSON tocando só no que mudou. O resto do texto fica como está:
//! a ordem, o recuo e a escrita dos números.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::ops::Range;

use serde::Serialize;
use serde_json::ser::{PrettyFormatter, Serializer};
use serde_json::value::RawValue;
use serde_json::{Map, Value};

/// Como o texto original é escrito.
struct Format<'a> {
    /// Um nível de recuo; vazio no JSON numa linha só.
    unit: &'a str,
    newline: &'static str,
}

impl<'a> Format<'a> {
    fn of(src: &'a str) -> Self {
        let unit = src.split_once('\n').map_or("", |(_, rest)| {
            let end = rest.len() - rest.trim_start_matches([' ', '\t']).len();
            rest.get(..end).unwrap_or_default()
        });
        let newline = if src.contains("\r\n") { "\r\n" } else { "\n" };
        Self { unit, newline }
    }

    /// A quebra de linha seguida do recuo; nada no JSON numa linha só.
    fn line(&self, indent: &str) -> String {
        if self.unit.is_empty() {
            String::new()
        } else {
            format!("{}{indent}", self.newline)
        }
    }

    /// `value` escrito por inteiro, para começar numa linha de recuo `indent`.
    fn render(&self, value: &Value, indent: &str) -> String {
        let value = tidy(value);
        if self.unit.is_empty() {
            return value.to_string();
        }
        let mut out = Vec::new();
        let formatter = PrettyFormatter::with_indent(self.unit.as_bytes());
        if value
            .serialize(&mut Serializer::with_formatter(&mut out, formatter))
            .is_err()
        {
            return value.to_string();
        }
        // As quebras dentro de textos saem escapadas: aqui só há as do recuo.
        String::from_utf8_lossy(&out).replace('\n', &self.line(indent))
    }
}

/// `10.0` é escrito `10`, como o `JSON.stringify` do Excalidraw.
pub(super) fn tidy(value: &Value) -> Value {
    const EXACT: f64 = 9_007_199_254_740_992.;
    match value {
        Value::Number(number) if number.is_f64() => match number.as_f64() {
            Some(n) if n.fract() == 0. && n.abs() < EXACT => Value::from(n as i64),
            _ => value.clone(),
        },
        Value::Array(items) => items.iter().map(tidy).collect(),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, value)| (key.clone(), tidy(value)))
                .collect(),
        ),
        _ => value.clone(),
    }
}

/// `src`, o texto de um valor JSON, transformado em `new`.
pub(super) fn patch(src: &str, new: &Value) -> String {
    rewrite(src, new, "", &Format::of(src))
}

fn rewrite(src: &str, new: &Value, indent: &str, format: &Format) -> String {
    let Ok(old) = serde_json::from_str::<Value>(src) else {
        return format.render(new, indent);
    };
    if old == *new {
        return src.to_owned();
    }
    let patched = match (&old, new) {
        (Value::Object(old), Value::Object(new))
            if !old.is_empty() && old.keys().all(|key| new.contains_key(key)) =>
        {
            object(src, old, new, indent, format)
        }
        (Value::Array(old), Value::Array(new)) if !old.is_empty() && !new.is_empty() => {
            array(src, old, new, indent, format)
        }
        _ => None,
    };
    patched.unwrap_or_else(|| format.render(new, indent))
}

/// Onde `part`, um pedaço de `src`, começa e termina.
fn span(src: &str, part: &RawValue) -> Range<usize> {
    let start = part.get().as_ptr() as usize - src.as_ptr() as usize;
    start..start + part.get().len()
}

/// Aplica as trocas, dadas do começo para o fim.
fn splice(src: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(range, _)| range.start);
    // Montado do começo ao fim: trocar no lugar empurraria o resto a cada vez.
    let mut out = String::with_capacity(src.len());
    let mut at = 0;
    for (range, text) in edits {
        out.push_str(src.get(at..range.start).unwrap_or_default());
        out.push_str(&text);
        at = range.end;
    }
    out.push_str(src.get(at..).unwrap_or_default());
    out
}

fn object(
    src: &str,
    old: &Map<String, Value>,
    new: &Map<String, Value>,
    indent: &str,
    format: &Format,
) -> Option<String> {
    let parts: BTreeMap<String, &RawValue> = serde_json::from_str(src).ok()?;
    let inner = format!("{indent}{}", format.unit);
    let mut edits = Vec::new();
    for (key, part) in &parts {
        let value = new.get(key)?;
        if old.get(key) != Some(value) {
            let text = rewrite(part.get(), value, &inner, format);
            edits.push((span(src, part), text));
        }
    }
    let end = parts.values().map(|part| span(src, part).end).max()?;
    let colon = if format.unit.is_empty() { ":" } else { ": " };
    let added: String = new
        .iter()
        .filter(|(key, _)| !old.contains_key(*key))
        .map(|(key, value)| {
            let line = format.line(&inner);
            let key = Value::from(key.as_str());
            format!(",{line}{key}{colon}{}", format.render(value, &inner))
        })
        .collect();
    edits.push((end..end, added));
    Some(splice(src, edits))
}

/// Para cada item de `new`, o de `old` que é o mesmo: pelo `id`, na ordem em que
/// ids repetidos aparecem, ou pela posição quando não há `id`.
fn matches(old: &[Value], new: &[Value]) -> Vec<Option<usize>> {
    let id = |item: &Value| item.get("id").and_then(Value::as_str).map(str::to_owned);
    let mut by_id: HashMap<String, VecDeque<usize>> = HashMap::new();
    for (ix, item) in old.iter().enumerate() {
        if let Some(id) = id(item) {
            by_id.entry(id).or_default().push_back(ix);
        }
    }
    new.iter()
        .enumerate()
        .map(|(ix, item)| match id(item) {
            Some(id) => by_id.get_mut(&id)?.pop_front(),
            None => old
                .get(ix)
                .filter(|old| old.get("id").is_none())
                .map(|_| ix),
        })
        .collect()
}

fn array(src: &str, old: &[Value], new: &[Value], indent: &str, format: &Format) -> Option<String> {
    let parts: Vec<&RawValue> = serde_json::from_str(src).ok()?;
    let inner = format!("{indent}{}", format.unit);
    let found = matches(old, new);
    let item = |value: &Value, at: Option<usize>| match at.and_then(|at| parts.get(at)) {
        Some(part) => rewrite(part.get(), value, &inner, format),
        None => format.render(value, &inner),
    };
    let same_places = old.len() == new.len() && found.iter().copied().eq((0..old.len()).map(Some));
    if same_places {
        let edits = parts
            .iter()
            .zip(old.iter().zip(new))
            .filter(|(_, (old, new))| old != new)
            .map(|(part, (_, new))| (span(src, part), rewrite(part.get(), new, &inner, format)))
            .collect();
        return Some(splice(src, edits));
    }
    // Entrou, saiu ou mudou de lugar: a lista é montada de novo, com o texto
    // original de cada item que já existia.
    let items: Vec<String> = new
        .iter()
        .zip(found)
        .map(|(value, at)| item(value, at))
        .collect();
    let line = format.line(&inner);
    Some(format!(
        "[{line}{}{}]",
        items.join(&format!(",{line}")),
        format.line(indent)
    ))
}

/// A linha, a partir de 1, onde começa o item `ix` da lista `key` de `src`.
pub(super) fn item_line(src: &str, key: &str, ix: usize) -> Option<usize> {
    let doc: BTreeMap<String, &RawValue> = serde_json::from_str(src).ok()?;
    let items: Vec<&RawValue> = serde_json::from_str(doc.get(key)?.get()).ok()?;
    let start = span(src, items.get(ix)?).start;
    Some(src.get(..start)?.matches('\n').count() + 1)
}
