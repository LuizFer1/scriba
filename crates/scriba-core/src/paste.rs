//! Colar: transformar o texto da área de transferência conforme o contexto.

use crate::links::is_openable_url;

/// `[selecionado](url)` quando uma URL aberta pelo Scriba é colada sobre um
/// texto de uma linha que não é URL. `(`, `)`, `<` e `>` da URL são codificados
/// para o link não quebrar, e `[` `]` do texto são escapados.
pub fn link_over_selection(selected: &str, pasted: &str) -> Option<String> {
    let url = pasted.trim();
    let single_line = !selected.contains(['\n', '\r']);
    if selected.is_empty()
        || !single_line
        || is_openable_url(selected.trim())
        || url.contains(char::is_whitespace)
        || !is_openable_url(url)
    {
        return None;
    }
    let url = url
        .replace('(', "%28")
        .replace(')', "%29")
        .replace('<', "%3C")
        .replace('>', "%3E");
    let label = selected.replace('[', "\\[").replace(']', "\\]");
    Some(format!("[{label}]({url})"))
}

#[cfg(test)]
mod tests {
    use super::link_over_selection as link;

    #[test]
    fn url_over_selection_becomes_a_link() {
        assert_eq!(
            link(
                "documentação do GPUI",
                " https://github.com/zed-industries/gpui\n"
            )
            .as_deref(),
            Some("[documentação do GPUI](https://github.com/zed-industries/gpui)")
        );
    }

    #[test]
    fn brackets_in_the_selection_are_escaped() {
        assert_eq!(
            link("a]b[c", "https://a.com").as_deref(),
            Some(r"[a\]b\[c](https://a.com)")
        );
    }

    #[test]
    fn needs_a_single_line_selection() {
        assert_eq!(link("", "https://a.com"), None);
        assert_eq!(link("a\nb", "https://a.com"), None);
    }

    #[test]
    fn rejects_what_is_not_an_openable_url() {
        for pasted in ["ftp://x", "https://", "https:// x", "javascript:alert(1)"] {
            assert_eq!(link("texto", pasted), None, "{pasted}");
        }
        assert_eq!(link("https://a.com", "https://b.com"), None);
    }

    #[test]
    fn scheme_ignores_case() {
        assert_eq!(
            link("escreva", "MAILTO:a@b.com").as_deref(),
            Some("[escreva](MAILTO:a@b.com)")
        );
    }

    #[test]
    fn parentheses_do_not_break_the_link() {
        assert_eq!(
            link("Rust", "https://x.org/a_(b)").as_deref(),
            Some("[Rust](https://x.org/a_%28b%29)")
        );
    }
}
