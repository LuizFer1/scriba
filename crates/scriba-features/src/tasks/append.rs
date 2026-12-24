//! Acrescentar uma tarefa nova ao fim de uma nota.

use jiff::civil::Date;

use super::model::TaskError;
use super::write::{FieldEdit, set_fields};

/// Devolve `content` com `- [ ] text` no fim, mantendo o estilo de quebra de
/// linha. Quebras e caracteres de controle do texto viram espaço.
pub fn append_task(content: &str, text: &str, due: Option<Date>) -> Result<String, TaskError> {
    let text: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    let text = text.trim();
    if text.is_empty() {
        return Err(TaskError::InvalidDescription);
    }
    let line = set_fields(&format!("- [ ] {text}"), &[FieldEdit::Due(due)])?;
    let eol = if content.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut out = content.to_owned();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push_str(eol);
    }
    out.push_str(&line);
    out.push_str(eol);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    #[test]
    fn appends_to_empty_and_unterminated_files() {
        assert_eq!(append_task("", "a", None).unwrap(), "- [ ] a\n");
        assert_eq!(append_task("x", "a", None).unwrap(), "x\n- [ ] a\n");
        assert_eq!(append_task("x\n", "a", None).unwrap(), "x\n- [ ] a\n");
    }

    #[test]
    fn keeps_crlf() {
        assert_eq!(append_task("x\r\n", "a", None).unwrap(), "x\r\n- [ ] a\r\n");
        assert_eq!(
            append_task("x\r\ny", "a", None).unwrap(),
            "x\r\ny\r\n- [ ] a\r\n"
        );
    }

    #[test]
    fn writes_due_in_dataview_format() {
        let out = append_task("", "a", Some(date(2026, 12, 20))).unwrap();
        assert_eq!(out, "- [ ] a [due:: 2026-12-20]\n");
    }

    #[test]
    fn newlines_become_one_line() {
        let out = append_task("", "a\n- [x] falsa", None).unwrap();
        assert_eq!(out, "- [ ] a - [x] falsa\n");
    }

    #[test]
    fn rejects_empty_text() {
        assert_eq!(
            append_task("x", " \n\t ", None),
            Err(TaskError::InvalidDescription)
        );
    }
}
