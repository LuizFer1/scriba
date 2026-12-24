//! As propriedades do frontmatter como `<table class="properties">`.

use super::html::escape;
use scriba_core::frontmatter::{self, Value};

/// A tabela das propriedades; vazia sem frontmatter.
pub(super) fn table(source: &str) -> String {
    let Some(properties) = frontmatter::properties(source).filter(|p| !p.is_empty()) else {
        return String::new();
    };
    let mut out = String::from("<table class=\"properties\">\n");
    for property in properties {
        let value = match property.value {
            Some(Value::Scalar(text)) => text,
            Some(Value::List(items)) => items.join(", "),
            Some(Value::Unsupported) => property.raw,
            None => String::new(),
        };
        out.push_str(&format!(
            "<tr><th>{}</th><td>{}</td></tr>\n",
            escape(&property.key),
            escape(&value)
        ));
    }
    out.push_str("</table>\n");
    out
}
